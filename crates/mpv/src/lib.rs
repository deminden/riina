//! The event worker owns the player; the GUI owns only its OpenGL render context.
mod auto_seek;
mod client_request;
pub use client_request::MpvPropertyFormat;
mod error;
pub use error::EngineError;
mod ffi;
pub mod gl_support;
mod hooks;
pub use hooks::{MpvHookContinuation, MpvHookRegistration};
mod pending;
mod playlist_feedback;
mod properties;
#[cfg(feature = "test-support")]
mod recording;
mod seek_feedback;
mod stream;
pub use stream::{StreamAttempt, StreamSource, StreamStatus};
pub mod thumbnail_generator;
pub mod video;
#[cfg(windows)]
mod windows_apartment;

use ffi::Api;
#[cfg(feature = "test-support")]
pub use recording::RecordingEngine;
use riina_core::{Command, Playback};
use std::{
    ffi::c_void,
    path::Path,
    rc::Rc,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::JoinHandle,
};

static DIAGNOSTIC_SINK: OnceLock<fn(&str)> = OnceLock::new();

pub fn set_diagnostic_sink(sink: fn(&str)) {
    // The value is set once; a later attempt keeps the first value.
    let _ = DIAGNOSTIC_SINK.set(sink);
}

fn diag(message: &str) {
    if let Some(sink) = DIAGNOSTIC_SINK.get() {
        sink(message);
    } else {
        // Native test binaries and library callers can run without an app log.
        use std::io::Write;
        // A diagnostic that cannot be written has nowhere else to go.
        let _ = writeln!(std::io::stderr(), "{message}");
    }
}

fn record_notice(playback: &mut Playback, severity: riina_core::NoticeSeverity, message: String) {
    diag(&format!("[{severity:?}] {message}"));
    playback.notices.push(severity, message);
}

macro_rules! diagnostic {
    ($($args:tt)*) => { $crate::diag(&format!($($args)*)) };
}

mod worker;
pub use worker::{
    EngineVersions, LocalMediaInfo, LocalMediaTags, decode_screenshot, read_engine_versions,
    read_local_media_info, watch_audio_devices,
};

enum Message {
    Intent(Command),
    PlaylistEdit(Command),
    MediaIntent { generation: u64, command: Command },
    FinalizeIdleMedia { generation: u64, request: u32 },
    FilterEdit(worker::filter_edits::Request),
    AudioEqualizer { gains: [f64; 10], revision: u64 },
    OpenStream(Command, StreamSource, StreamAttempt),
    Client(client_request::Request),
    RenderingReady,
    Wake,
    Shutdown,
}

enum IntentRoute {
    Global,
    Media(u64),
    IdleMedia { generation: u64, request: u32 },
    PlaylistEdit,
    FilterEdit(worker::filter_edits::Target),
    AudioEqualizer(u64),
}

struct WakeupContext {
    sender: SyncSender<Message>,
    queued: AtomicBool,
}

impl WakeupContext {
    fn signal(&self) {
        if self.queued.swap(true, Ordering::AcqRel) {
            return;
        }
        if self.sender.try_send(Message::Wake).is_err() {
            // A full queue already guarantees the worker has work to consume;
            // let the next native notification request another wake if needed.
            self.queued.store(false, Ordering::Release);
        }
    }
}

struct Owner {
    sender: SyncSender<Message>,
    stopped: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Owner {
    fn drop(&mut self) {
        // Renderers retain the owner, so this runs only after render contexts are freed.
        let _ = self.sender.send(Message::Shutdown);
        trace_shutdown("shutdown intent delivered; joining event worker");
        if let Some(thread) = self.thread.take() {
            if thread.join().is_ok() {
                trace_shutdown("event worker joined");
            } else {
                diagnostic!("The native player event worker panicked during shutdown");
            }
        }
    }
}

fn trace_shutdown(stage: &str) {
    if std::env::var_os("RIINA_TEST_TRACE_SHUTDOWN").is_some() {
        diagnostic!("mpv shutdown: {stage}");
    }
}

#[derive(Clone)]
pub struct Player {
    owner: Rc<Owner>,
    api: Api,
    handle: usize,
}

#[derive(Clone)]
enum CommandQueue {
    Native(SyncSender<Message>),
    #[cfg(feature = "test-support")]
    Recording(SyncSender<Command>),
}

#[derive(Clone)]
pub struct CommandSender {
    sender: CommandQueue,
    stopped: Arc<AtomicBool>,
}

impl CommandSender {
    pub fn send(&self, command: Command) -> Result<(), EngineError> {
        self.enqueue(command, IntentRoute::Global)
    }

    /// Report only native-accepted additions or a successful clear to the player.
    pub fn send_playlist_edit(&self, command: Command) -> Result<(), EngineError> {
        if playlist_feedback::Edit::for_command(&command).is_none() {
            return Err(EngineError::InvalidArgument {
                reason: "The command is not a user playlist addition or clear",
            });
        }
        self.enqueue(command, IntentRoute::PlaylistEdit)
    }

    /// Track a player edit using an increasing revision local to this engine.
    pub fn send_audio_equalizer(&self, gains: [f64; 10], revision: u64) -> Result<(), EngineError> {
        self.enqueue(
            Command::AudioEqualizer(gains),
            IntentRoute::AudioEqualizer(revision),
        )
    }

    /// Discard this intent if native playback has moved to a different media.
    pub fn send_for_media(&self, generation: u64, command: Command) -> Result<(), EngineError> {
        self.enqueue(command, IntentRoute::Media(generation))
    }

    /// Confirm a terminal idle state only while the same file still owns it.
    pub fn finalize_idle_media(&self, generation: u64, request: u32) -> Result<(), EngineError> {
        self.enqueue(
            Command::Stop(Some(request)),
            IntentRoute::IdleMedia {
                generation,
                request,
            },
        )
    }

    /// Report successful user filter edits through the requesting playback session.
    pub fn send_filter_edit(
        &self,
        generation: u64,
        command: Command,
        name: String,
    ) -> Result<(), EngineError> {
        let target = worker::filter_edits::Target::named(generation, &command, name)?;
        self.enqueue(command, IntentRoute::FilterEdit(target))
    }

    /// Keep row edits tied to the exact filter chain displayed by the editor.
    pub fn send_indexed_filter_edit(
        &self,
        generation: u64,
        command: Command,
        expected: Vec<riina_core::crop::VideoFilter>,
    ) -> Result<(), EngineError> {
        let target = worker::filter_edits::Target::indexed(generation, &command, expected)?;
        self.enqueue(command, IntentRoute::FilterEdit(target))
    }

    fn enqueue(&self, command: Command, route: IntentRoute) -> Result<(), EngineError> {
        if command == Command::Shutdown {
            return Err(EngineError::ReservedShutdown);
        }
        if self.stopped.load(Ordering::Acquire) {
            return Err(EngineError::Stopped);
        }
        match &self.sender {
            CommandQueue::Native(sender) => {
                let message = match route {
                    IntentRoute::Global => Message::Intent(command),
                    IntentRoute::Media(generation) => Message::MediaIntent {
                        generation,
                        command,
                    },
                    IntentRoute::IdleMedia {
                        generation,
                        request,
                    } => Message::FinalizeIdleMedia {
                        generation,
                        request,
                    },
                    IntentRoute::PlaylistEdit => Message::PlaylistEdit(command),
                    IntentRoute::FilterEdit(target) => {
                        Message::FilterEdit(worker::filter_edits::Request { command, target })
                    }
                    IntentRoute::AudioEqualizer(revision) => {
                        let Command::AudioEqualizer(gains) = command else {
                            return Err(EngineError::InvalidArgument {
                                reason: "Expected an audio equalizer command",
                            });
                        };
                        Message::AudioEqualizer { gains, revision }
                    }
                };
                sender.try_send(message).map_err(send_error)
            }
            #[cfg(feature = "test-support")]
            CommandQueue::Recording(sender) => sender.try_send(command).map_err(send_error),
        }
    }

    /// All accepted intents use the same FIFO; a full queue rejects explicitly.
    /// Never defer an action on an independent thread where later input can pass it.
    pub fn toggle_pause(&self) -> Result<(), EngineError> {
        self.send(Command::TogglePause)
    }

    pub fn set_paused(&self, paused: bool) -> Result<(), EngineError> {
        self.send(Command::SetPaused(paused))
    }
}

fn send_error<T>(error: mpsc::TrySendError<T>) -> EngineError {
    match error {
        mpsc::TrySendError::Full(_) => EngineError::QueueFull,
        mpsc::TrySendError::Disconnected(_) => EngineError::Stopped,
    }
}

unsafe extern "C" fn wakeup(context: *mut c_void) {
    // SAFETY: the worker retains this context through native core destruction,
    // including callbacks already in flight when it unregisters the wakeup callback.
    let wakeup = unsafe { &*(context.cast::<WakeupContext>()) };
    wakeup.signal();
}

/// Native options and the Riina setting that must be checked against discovery.
#[derive(Default)]
pub struct StartupOptions {
    pub mpv: Vec<(String, String)>,
    pub preferred_audio_device: Option<String>,
    /// Open sources without the display's ICC profile.
    pub skip_icc_profile: bool,
}

impl From<Vec<(String, String)>> for StartupOptions {
    fn from(mpv: Vec<(String, String)>) -> Self {
        Self {
            mpv,
            preferred_audio_device: None,
            skip_icc_profile: false,
        }
    }
}

impl Player {
    pub fn start(
        path: &Path,
        headless: bool,
        notify: impl Fn(Arc<Playback>) + Send + 'static,
    ) -> Result<Self, EngineError> {
        Self::start_with_options(path, headless, Vec::new(), notify)
    }

    pub fn start_with_options(
        path: &Path,
        headless: bool,
        options: impl Into<StartupOptions>,
        notify: impl Fn(Arc<Playback>) + Send + 'static,
    ) -> Result<Self, EngineError> {
        Self::start_options(path, headless, options.into(), notify)
    }

    /// Experimental native VO. The caller must retain the HWND until Player drops.
    /// mpv creates its child video window; no render API context may use this player.
    #[cfg(target_os = "windows")]
    pub fn start_native_window(
        path: &Path,
        window: u32,
        options: impl Into<StartupOptions>,
        notify: impl Fn(Arc<Playback>) + Send + 'static,
    ) -> Result<Self, EngineError> {
        if window == 0 {
            return Err(EngineError::InvalidArgument {
                reason: "Native output requires a live HWND",
            });
        }
        // Once a file opens, the embedded VO can display subtitles even
        // when there is no video track. An explicit user option takes precedence.
        let mut options = options.into();
        if !options.mpv.iter().any(|(name, _)| name == "force-window") {
            options.mpv.push(("force-window".into(), "yes".into()));
        }
        options.mpv.extend([
            ("vo".into(), "gpu-next".into()),
            ("wid".into(), window.to_string()),
            ("gpu-api".into(), "d3d11".into()),
            ("gpu-context".into(), "d3d11".into()),
            ("d3d11-output-format".into(), "rgba16f".into()),
            ("target-colorspace-hint".into(), "auto".into()),
            // Riina owns video-size policy and synchronizes its host and mpv
            // child surface. Letting mpv resize the embedded window itself
            // races that geometry update during playlist handoffs.
            ("auto-window-resize".into(), "no".into()),
            ("prefetch-playlist".into(), "yes".into()),
        ]);
        Self::start_options(path, false, options, notify)
    }

    fn start_options(
        path: &Path,
        headless: bool,
        options: StartupOptions,
        notify: impl Fn(Arc<Playback>) + Send + 'static,
    ) -> Result<Self, EngineError> {
        let api = Api::load(path)?;
        let (sender, receiver) = mpsc::sync_channel(64);
        let stopped = Arc::new(AtomicBool::new(false));
        let (ready, started) = mpsc::sync_channel(1);
        let worker = worker::Start {
            api: api.clone(),
            headless,
            options,
            notify,
            receiver,
            callback_sender: sender.clone(),
            stopped: stopped.clone(),
            ready,
        };
        let thread = std::thread::Builder::new()
            .name("mpv-events".into())
            .spawn(move || worker.run())
            .map_err(EngineError::WorkerStart)?;
        let handle = started.recv().map_err(EngineError::WorkerHandshake)??;
        Ok(Self {
            owner: Rc::new(Owner {
                sender,
                stopped,
                thread: Some(thread),
            }),
            api,
            handle,
        })
    }

    pub fn send(&self, command: Command) -> Result<(), EngineError> {
        self.command_sender().send(command)
    }

    pub fn is_stopped(&self) -> bool {
        self.owner.stopped.load(Ordering::Acquire)
    }

    /// The libmpv render context is live and can receive subtitle-only frames.
    pub fn rendering_ready(&self) -> Result<(), EngineError> {
        if self.is_stopped() {
            return Err(EngineError::Stopped);
        }
        self.owner
            .sender
            .try_send(Message::RenderingReady)
            .map_err(send_error)
    }

    pub fn command_sender(&self) -> CommandSender {
        CommandSender {
            sender: CommandQueue::Native(self.owner.sender.clone()),
            stopped: self.owner.stopped.clone(),
        }
    }
}

#[cfg(test)]
mod command_sender_tests;
