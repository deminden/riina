//! Own the native worker from initialization through render-safe shutdown.
use super::{Handle, WorkerState, audio_route, timeline_queue};
use crate::{
    EngineError, Message, StartupOptions, WakeupContext, ffi::Api, pending::WindowProperty,
    properties::observations, record_notice, trace_shutdown,
};
use riina_core::{NoticeSeverity, Playback};
use std::{
    ffi::CString,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender},
    },
};

pub(crate) struct Start<N> {
    pub(crate) api: Api,
    pub(crate) headless: bool,
    pub(crate) options: StartupOptions,
    pub(crate) notify: N,
    pub(crate) receiver: Receiver<Message>,
    pub(crate) callback_sender: SyncSender<Message>,
    pub(crate) stopped: Arc<AtomicBool>,
    pub(crate) ready: SyncSender<Result<usize, EngineError>>,
}

impl<N: Fn(Arc<Playback>)> Start<N> {
    pub(crate) fn run(self) {
        let Self {
            api,
            headless,
            options,
            notify,
            receiver,
            callback_sender,
            stopped,
            ready,
        } = self;
        #[cfg(windows)]
        let _apartment = match crate::windows_apartment::Apartment::initialize() {
            Ok(apartment) => apartment,
            Err(error) => {
                // The requester may have stopped waiting; the reply then has no recipient.
                let _ = ready.send(Err(error));
                return;
            }
        };
        let mut handle = match Handle::new(api) {
            Ok(handle) => handle,
            Err(error) => {
                // The requester may have stopped waiting; the reply then has no recipient.
                let _ = ready.send(Err(error));
                return;
            }
        };
        let mut enable_audio_subtitle_surface = !headless
            && !options
                .mpv
                .iter()
                .any(|(name, _)| matches!(name.as_str(), "force-window" | "wid"));
        let color_output = options.color_output;
        let clears_initial_geometry = options
            .mpv
            .iter()
            .any(|(name, value)| name == "geometry" && value.is_empty());
        let error = match configure(&mut handle, headless, options) {
            Ok(ignored) => (!ignored.is_empty())
                .then(|| format!("Some mpv options were ignored: {}", ignored.join("; "))),
            Err(error) => {
                // The requester may have stopped waiting; the reply then has no recipient.
                let _ = ready.send(Err(error));
                return;
            }
        };
        handle.register_wakeup(Box::new(WakeupContext {
            sender: callback_sender.clone(),
            queued: AtomicBool::new(false),
        }));
        // The render API may borrow the registered address. The worker owns the core.
        let _ = ready.send(Ok(handle.address()));
        let mut state = WorkerState {
            playback: Playback {
                volume: 100.0,
                speed: 1.0,
                color_output,
                initial_window_geometry: clears_initial_geometry.then(Default::default),
                ..Default::default()
            },
            next_observer: 1,
            ..Default::default()
        };

        if let Some(message) = error {
            record_notice(&mut state.playback, NoticeSeverity::Warning, message);
        }

        let mut deferred = None;
        loop {
            let (message, ready) = if let Some(message) = state.take_ready_intent() {
                (message, true)
            } else {
                let Some(message) = deferred
                    .take()
                    .or_else(|| state.hooks.next_message(&receiver, state.next_deadline()))
                else {
                    break;
                };
                let (message, next) = timeline_queue::latest(message, &receiver);
                deferred = next;
                (message, false)
            };
            if accept_shutdown(&message) {
                break;
            }
            let handled = catch_unwind(AssertUnwindSafe(|| {
                if !ready {
                    match &message {
                        Message::AudioEqualizer { revision, .. } => {
                            state.audio_equalizer_writes.received(*revision);
                        }
                        Message::Intent(command) => {
                            if let Some((property, revision)) = WindowProperty::for_command(command)
                            {
                                state.window_writes(property).desktop.received(revision);
                            }
                        }
                        _ => {}
                    }
                }
                if !ready && state.should_defer_intent(&message) {
                    state.defer_intent(message);
                } else {
                    state.handle_message(
                        message,
                        &mut handle,
                        &callback_sender,
                        &notify,
                        &mut enable_audio_subtitle_surface,
                    );
                }
                if state.drain_events(&mut handle, &callback_sender) {
                    state.advance_playlist_submission(&handle);
                    state.request_playlist_order(&handle);
                    state.script_input.request_due(&handle);
                    state.repair_audio_output(&handle);
                    state.stop_cancelled_stream(&handle);
                    state.hooks.continue_ready(&handle);
                    state.publish(&notify);
                }
            }));
            if state.playback.engine_shutdown || handled.is_err() {
                stopped.store(true, Ordering::Release);
                if state.playback.engine_shutdown {
                    trace_shutdown("native shutdown observed; waiting for render owners");
                } else {
                    state.retire_after_panic(&handle);
                }
                let terminal = Arc::new(std::mem::take(&mut state.playback));
                drop(state);
                // A panicking observer must not stop the engine thread.
                let _ = catch_unwind(AssertUnwindSafe(|| notify(terminal)));
                // The final owner releases all render contexts before acknowledging shutdown.
                for queued in deferred.into_iter().chain(&receiver) {
                    if accept_shutdown(&queued) {
                        break;
                    }
                }
                return;
            }
        }
        state.finish_shutdown(&handle, &notify);
    }
}

fn accept_shutdown(message: &Message) -> bool {
    if matches!(message, Message::Shutdown) {
        // Only the final owner can terminate the core after the render contexts are freed.
        trace_shutdown("shutdown accepted; terminating pending playback work");
        true
    } else {
        false
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "Fixed startup option strings contain no interior NULs"
)]
fn configure(
    handle: &mut Handle,
    headless: bool,
    options: StartupOptions,
) -> Result<Vec<String>, EngineError> {
    for (name, value) in [
        ("config", "no"),
        ("load-scripts", "no"),
        // The app owns the selected profile. Older engines also check their
        // standalone shortcuts before the console's text fallback.
        ("input-default-bindings", "no"),
        // Forwarded text can contain up to 64 characters in one UI event.
        ("input-key-fifo-size", "128"),
        ("idle", "yes"),
        ("vo", if headless { "null" } else { "libmpv" }),
        ("volume-max", "100"),
        ("terminal", "no"),
        // The app registers the player with the Windows media controls itself.
        #[cfg(windows)]
        ("media-controls", "no"),
        ("hwdec", "auto-safe"),
        ("keep-open", "yes"),
        // IINA's secondary override defaults to scale, whereas
        // mpv defaults to stripping the secondary lane's styles.
        ("sub-ass-override", "scale"),
        ("secondary-sub-ass-override", "scale"),
        ("deinterlace", "no"),
        ("screenshot-format", "png"),
        ("screenshot-template", "%F-%n"),
        // Reference still-image encoding uses SVT's AVIF mode;
        // the engine's default encoder/options can differ.
        ("screenshot-avif-encoder", "libsvtav1"),
        ("screenshot-avif-opts", "svtav1-params=avif=1"),
        // mpv can otherwise select RGB or 4:2:2 from the rendered frame,
        // including RGB from a GPU-rendered SDR screenshot. SVT needs 4:2:0.
        ("screenshot-avif-pixfmt", "yuv420p10le"),
        ("sub-font-size", "55"),
        (
            "sub-font",
            riina_core::subtitle_controls::DEFAULT_SUBTITLE_FONT,
        ),
        ("sub-outline-size", "3"),
        ("sub-color", "1/1/1/1"),
        ("sub-outline-color", "0/0/0/1"),
        ("sub-back-color", "0/0/0/0"),
        ("sub-bold", "no"),
        ("sub-italic", "no"),
        ("sub-blur", "0"),
        ("sub-spacing", "0"),
        ("sub-shadow-offset", "0"),
        // Loop points belong to the current media, unlike volume
        // and speed. Reset in mpv too, not just in our UI snapshot.
        ("reset-on-next-file", "ab-loop-a,ab-loop-b"),
    ] {
        let key = CString::new(name).unwrap();
        let value = CString::new(value).unwrap();
        handle
            .set_option(&key, &value)
            .map_err(|source| EngineError::RequiredStartupOption {
                name,
                source: Box::new(source),
            })?;
    }
    // Converting one captured picture gains nothing from a thread per processor core.
    // Engines without this converter also lack its option.
    let _ = handle.set_option(c"zimg-threads", c"4");
    if options.reads_one_file {
        handle.omit_viewer_features();
    }
    let mut ignored = Vec::new();
    let explicit_device = options.mpv.iter().any(|(key, _)| key == "audio-device");
    for (key, value) in options.mpv {
        let key = CString::new(key).map_err(EngineError::StartupOption)?;
        let value = CString::new(value).map_err(EngineError::StartupOption)?;
        if let Err(error) = handle.set_option(&key, &value) {
            // IINA reports invalid optional preferences while keeping media playable.
            ignored.push(format!("{}: {error}", key.to_string_lossy()));
        }
    }
    handle.initialize()?;
    if !explicit_device
        && let Some(device) = options.preferred_audio_device
        && let Err(error) = audio_route::apply_preferred_device(handle, &device)
    {
        ignored.push(format!("audio-device: {error}"));
    }
    for property in observations() {
        handle.observe(0, property.name, property.format)?;
    }
    Ok(ignored)
}
