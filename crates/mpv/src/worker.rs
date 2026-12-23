//! Native commands and events are serialized on the event thread.
mod audio_catalog;
mod audio_equalizer;
mod audio_route;
mod client;
mod command_reply;
mod events;
pub(crate) mod filter_edits;
mod folder_discovery;
mod handle;
mod hooks;
mod idle_probe;
mod intent;
mod intent_queue;
mod load_resume;
mod local_probe;
mod loop_mode;
mod matched_subtitle;
mod media_probe;
mod playlist_end;
mod playlist_order;
mod playlist_shuffle;
mod property_writes;
mod runtime;
mod screenshot_decode;
mod script_input;
mod speed_scroll;
mod stream;
mod submission;
mod subtitle_reload;
mod timeline_queue;
mod version_probe;
mod window_properties;
pub use audio_catalog::watch_audio_devices;
pub use media_probe::{LocalMediaInfo, LocalMediaTags, read_local_media_info};
pub(super) use runtime::Start;
pub use screenshot_decode::decode_screenshot;
pub use version_probe::{EngineVersions, read_engine_versions};

use self::handle::{EventRef, Handle};
use self::load_resume::Resume;
use super::{Message, diag, record_notice};
use crate::{
    EngineError,
    auto_seek::AutoSeek,
    client_request::{Operation, Pending, Request},
    ffi::format,
    pending::{PendingCommand, ReplyKind, WindowProperty},
    playlist_feedback::{Edit, PendingEdits},
    seek_feedback::{self, SeekFeedback},
};
use riina_core::{Command, NoticeSeverity, Phase, Playback};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    ffi::{CString, c_int},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, mpsc::SyncSender},
    time::Instant,
};

#[derive(Default)]
struct WorkerState {
    playback: Playback,
    audio_equalizer_writes: property_writes::Writes,
    fullscreen_writes: window_properties::WindowWrites,
    window_scale_writes: window_properties::WindowWrites,
    audio_route: audio_route::Watch,
    pending_audio_change: Option<(u64, String)>,
    next_id: u64,
    observers: BTreeMap<u64, String>,
    next_observer: u64,
    pending: HashMap<u64, PendingCommand>,
    screenshot_completions: Vec<riina_core::screenshot::Completion>,
    pending_stop: Option<(u64, u32)>,
    playlist_edits: PendingEdits,
    filter_edits: filter_edits::Queue,
    subtitle_reload: Option<subtitle_reload::Reload>,
    matched_subtitle: Option<matched_subtitle::Selection>,
    client_requests: HashMap<u64, Pending>,
    hooks: hooks::Hooks,
    script_input: script_input::Watch,
    volume_boost: bool,
    speed_from_arrow: bool,
    speed_scroll: speed_scroll::Scroll,
    loop_edits: loop_mode::Edits,
    adjusted_volume_read: Option<(u64, u64)>,
    folder_discovery: folder_discovery::FolderDiscovery,
    playlist_end: playlist_end::EndHook,
    load_resume: Resume,
    playlist_order: playlist_order::Order,
    deferred_intents: VecDeque<Message>,
    playlist_submission: Option<submission::Plan>,
    playlist_shuffle: playlist_shuffle::PlaylistShuffle,
    /// The colors of the source whose conversion was last requested.
    converted_source: Option<(String, String)>,
    playlist_insertion: Option<PlaylistInsertion>,
    seek_pending: bool,
    event_names: HashMap<c_int, Option<Arc<str>>>,
    revision: u64,
    published_revision: Option<u64>,
    seek_feedback: SeekFeedback,
    auto_seek: AutoSeek,
    stream: Option<stream::StreamLoad>,
    active_entry: Option<i64>,
    stream_auth: stream::AuthenticationHook,
}

enum PlaylistInsertion {
    Submitted(u64),
    Confirmed(i64),
}

impl WorkerState {
    fn handle_message(
        &mut self,
        message: Message,
        handle: &mut Handle,
        wake: &SyncSender<Message>,
        notify: &impl Fn(Arc<Playback>),
        enable_audio_subtitle_surface: &mut bool,
    ) {
        match message {
            Message::Wake => handle.acknowledge_wakeup(),
            Message::Intent(command @ Command::ObserveMpvProperty(_)) => {
                self.observe_dynamic(handle, &command, notify);
            }
            Message::Intent(command) => self.handle_intent(handle, command),
            Message::PlaylistEdit(command) => {
                let edit = Edit::for_command(&command);
                self.handle_intent_with_stream(handle, command, None, edit);
            }
            Message::MediaIntent {
                generation,
                command,
            } => {
                if self.drain_events(handle, wake) && self.accepts_media_intent(generation) {
                    self.handle_intent(handle, command);
                }
            }
            Message::FinalizeIdleMedia {
                generation,
                request,
            } => {
                if self.drain_events(handle, wake) {
                    self.finalize_idle_media(handle, generation, request);
                }
            }
            Message::FilterEdit(request) => self.enqueue_filter_edit(request),
            Message::AudioEqualizer { gains, revision } => {
                self.write_audio_equalizer(handle, gains, revision);
            }
            Message::OpenStream(command, source, attempt) => {
                self.open_stream(handle, command, source, attempt);
            }
            Message::Client(request) => {
                if !matches!(request.operation, Operation::RegisterHook(_))
                    || self.drain_events(handle, wake)
                {
                    self.request_client(handle, request);
                }
            }
            Message::RenderingReady => {
                self.prepare_subtitle_surface(handle, enable_audio_subtitle_surface);
            }
            Message::Shutdown => {}
        }
    }

    fn retire_after_panic(&mut self, handle: &Handle) {
        diag("The native player event worker stopped unexpectedly");
        self.playback.phase = Phase::Failed;
        record_notice(
            &mut self.playback,
            NoticeSeverity::Error,
            "The playback engine stopped unexpectedly; reopen the file".into(),
        );
        self.hooks.continue_all(handle);
        self.continue_stream_auth(handle);
        self.release_playlist_end_hook(handle);
        handle.stop_after_panic();
    }

    fn finalize_idle_media(&mut self, handle: &Handle, generation: u64, request: u32) {
        if self.pending_stop.is_some()
            || !self.media_generation_is_current(generation)
            || !self.playback.idle_for_finalization()
        {
            return;
        }
        if self.playback.stopped_idle_by_engine() {
            // A native Stop already ended the file. Respect its keep-playlist flag.
            self.playback.stopped_by = Some(request);
            self.mark_changed();
        } else {
            self.handle_intent(handle, Command::Stop(Some(request)));
        }
    }

    fn prepare_subtitle_surface(&mut self, handle: &Handle, enabled: &mut bool) {
        if std::mem::take(enabled)
            && let Err(error) = handle.set_option(c"force-window", c"immediate")
        {
            self.mark_changed();
            record_notice(
                &mut self.playback,
                NoticeSeverity::Warning,
                format!("Could not prepare video output for audio-only subtitles: {error}"),
            );
        }
    }

    fn finish_shutdown(&mut self, handle: &Handle, notify: &impl Fn(Arc<Playback>)) {
        self.hooks.continue_all(handle);
        self.continue_stream_auth(handle);
        self.release_playlist_end_hook(handle);
        if self.playback.save_position_on_quit != Some(true)
            || !matches!(
                self.playback.phase,
                Phase::Playing | Phase::Paused | Phase::Buffering | Phase::Seeking
            )
        {
            return;
        }
        // Destroying a libmpv client skips the native quit command's save step.
        if let Err(error) = handle.write_watch_later() {
            diag(&format!(
                "Could not save playback position on close: {error}"
            ));
            return;
        }
        self.watch_later_changed();
        // A panicking observer must not stop the engine thread.
        let _ = catch_unwind(AssertUnwindSafe(|| self.publish(notify)));
    }

    fn watch_later_changed(&mut self) {
        self.playback.watch_later_revision = self.playback.watch_later_revision.wrapping_add(1);
        self.mark_changed();
    }

    fn next_deadline(&self) -> Option<Instant> {
        self.script_input
            .deadline()
            .into_iter()
            .chain(self.filter_edits.deadline())
            .chain(
                self.subtitle_reload
                    .as_ref()
                    .and_then(subtitle_reload::Reload::deadline),
            )
            .min()
    }

    fn mark_changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    fn repair_audio_output(&mut self, handle: &Handle) {
        if self
            .pending_audio_change
            .as_ref()
            .is_some_and(|(_, device)| {
                self.playback.audio_device.as_deref() == Some(device.as_str())
            })
        {
            self.pending_audio_change = None;
        }
        if let Some(device) = self
            .audio_route
            .observe(&self.playback, self.pending_audio_change.is_some())
        {
            self.handle_intent(handle, Command::AudioDevice(device));
        }
    }

    fn publish(&mut self, notify: &impl Fn(Arc<Playback>)) {
        if self.published_revision == Some(self.revision) {
            return;
        }
        self.playback.reconcile();
        self.publish_open_feedback();
        self.playback.screenshot_completions =
            std::mem::take(&mut self.screenshot_completions).into();
        notify(Arc::new(self.playback.clone()));
        self.published_revision = Some(self.revision);
    }

    fn observe_dynamic(
        &mut self,
        handle: &Handle,
        command: &Command,
        notify: &impl Fn(Arc<Playback>),
    ) {
        let Command::ObserveMpvProperty(property) = command else {
            return;
        };
        if self.observers.values().any(|observed| observed == property) {
            return;
        }
        if let Err(error) = self.add_observer(handle, command, property) {
            record_notice(&mut self.playback, NoticeSeverity::Error, error);
        }
        if self.playback.error().is_some() {
            self.mark_changed();
            self.publish(notify);
        }
    }

    fn add_observer(
        &mut self,
        handle: &Handle,
        command: &Command,
        property: &str,
    ) -> Result<(), String> {
        if self.observers.len() >= riina_core::MAX_PLUGIN_OBSERVED_MPV_PROPERTIES {
            return Err(format!(
                "Player has reached the {} observed mpv property limit",
                riina_core::MAX_PLUGIN_OBSERVED_MPV_PROPERTIES
            ));
        }
        command
            .plan(&self.playback)
            .map_err(|error| error.to_string())?;
        let name = CString::new(property).map_err(|error| error.to_string())?;
        handle
            .observe(self.next_observer, &name, format::NODE)
            .map_err(|error| format!("Could not observe mpv property {property}: {error}"))?;
        self.observers
            .insert(self.next_observer, property.to_owned());
        self.next_observer = self.next_observer.saturating_add(1);
        Ok(())
    }

    fn accepts_media_intent(&self, generation: u64) -> bool {
        self.media_generation_is_current(generation)
            && !matches!(
                self.playback.phase,
                Phase::Loading | Phase::Stopped | Phase::Failed
            )
    }

    fn media_generation_is_current(&self, generation: u64) -> bool {
        self.playback.generation == generation
            && !self
                .pending
                .values()
                .any(|pending| pending.generation == generation && pending.changes_media)
    }

    fn volume_limit(&self) -> f64 {
        if self.volume_boost { 200.0 } else { 100.0 }
    }

    fn retire_stop(&mut self) {
        self.pending_stop = None;
        if self.playback.stopped_by.take().is_some() {
            self.mark_changed();
        }
    }
}

fn writes_property(args: &[String], name: &str) -> bool {
    matches!(
        args,
        [verb, property, ..]
            if property == name
                && matches!(verb.as_str(), "set" | "add" | "multiply" | "cycle" | "cycle-values")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publication_delivers_each_screenshot_with_its_original_generation() {
        let mut worker = WorkerState::default();
        let deliveries = std::cell::RefCell::new(Vec::new());
        let notify = |state| deliveries.borrow_mut().push(state);
        worker.playback.begin_load();
        worker.complete_screenshot(1, "current.png".into());
        worker.complete_screenshot(0, "previous.png".into());
        worker.publish(&notify);
        worker.mark_changed();
        worker.publish(&notify);

        let deliveries = deliveries.into_inner();
        let captured = &deliveries[0];
        assert_eq!(captured.completed_screenshots, 2);
        let receipts: Vec<_> = captured
            .screenshot_completions
            .iter()
            .map(|capture| (capture.generation, capture.sequence, capture.path.as_str()))
            .collect();
        assert_eq!(receipts, [(1, 1, "current.png"), (0, 2, "previous.png")]);
        assert_eq!(captured.latest_screenshot.as_ref().unwrap().sequence, 1);
        assert!(deliveries[1].screenshot_completions.is_empty());
        assert_eq!(deliveries[1].latest_screenshot, captured.latest_screenshot);
    }

    #[test]
    fn scoped_transport_ignores_an_old_or_replacing_media_generation() {
        let mut worker = WorkerState {
            playback: Playback {
                generation: 4,
                phase: Phase::Playing,
                ..Playback::default()
            },
            ..WorkerState::default()
        };
        assert!(!worker.accepts_media_intent(3));
        assert!(worker.accepts_media_intent(4));
        for (mode, accepts) in [("append", true), ("insert-at", true), ("replace", false)] {
            let args = [
                "loadfile".to_owned(),
                "media.mkv".to_owned(),
                mode.to_owned(),
            ];
            worker.pending.insert(
                1,
                PendingCommand {
                    generation: 4,
                    label: "loadfile".into(),
                    kind: ReplyKind::Plain,
                    changes_media: intent::changes_media(&args),
                    changes_watch_later: false,
                },
            );
            assert_eq!(worker.accepts_media_intent(4), accepts);
        }
        worker.pending.clear();
        worker.playback.phase = Phase::Loading;
        assert!(!worker.accepts_media_intent(4));
    }

    #[test]
    fn an_empty_drain_keeps_the_current_publication() {
        let mut worker = WorkerState::default();
        let deliveries = std::cell::RefCell::new(Vec::new());
        let notify = |state| deliveries.borrow_mut().push(state);
        worker.publish(&notify);
        worker.publish(&notify);
        worker.playback.position = Some(0.1);
        worker.mark_changed();
        worker.publish(&notify);
        worker.publish(&notify);
        let states = deliveries.into_inner();
        assert_eq!(states.len(), 2);
        assert_eq!(states[0].position, None);
        assert_eq!(states[1].position, Some(0.1));
    }
}
