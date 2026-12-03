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
    pending::{CaptureReply, PendingCommand, ReplyKind, WindowProperty},
    playlist_feedback::{Edit, PendingEdits},
    seek_feedback::{self, SeekFeedback},
};
use riina_core::{
    Command, NoticeSeverity, Phase, Playback,
    key_bindings::{MpvInputOwner, mpv_command_prefix_len},
};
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

    fn handle_intent(&mut self, handle: &Handle, command: Command) {
        if let Some((property, revision)) = WindowProperty::for_command(&command) {
            self.write_window_property(handle, &command, property, revision);
            return;
        }
        if let Some(result) = self.read_before_intent(handle, &command) {
            if let Err(error) = result {
                record_notice(&mut self.playback, NoticeSeverity::Error, error.to_string());
                self.mark_changed();
            }
            return;
        }
        if matches!(command, Command::SubtitleEncoding(_)) {
            if let Err(error) = self.change_subtitle_encoding(handle, &command) {
                self.report_subtitle_reload_error(error);
            }
            return;
        }
        if self.retain_subtitle_selection(&command) {
            return;
        }
        if let Command::MpvScriptKeys { owner, keys } = &command {
            // Escape may close a script between UI submission and worker delivery.
            let active = match owner {
                MpvInputOwner::Console => {
                    self.playback.mpv_console_open && self.playback.mpv_console_keys_active
                }
                MpvInputOwner::Statistics => {
                    !self.playback.mpv_console_open
                        && keys
                            .iter()
                            .all(|key| self.playback.mpv_statistics_keys.contains(key))
                }
            };
            if !active {
                return;
            }
            if *owner == MpvInputOwner::Statistics {
                self.script_input.schedule();
            }
        }
        self.handle_intent_with_stream(handle, command, None, None);
    }

    fn read_before_intent(
        &mut self,
        handle: &Handle,
        command: &Command,
    ) -> Option<Result<u64, EngineError>> {
        match command {
            Command::ScrollSpeed(fraction) => Some(self.read_scroll_speed(handle, *fraction)),
            command if loop_mode::reads_mode(command) => {
                Some(self.read_loop_mode(handle, command.clone()))
            }
            _ => None,
        }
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

    fn handle_intent_with_stream(
        &mut self,
        handle: &Handle,
        command: Command,
        stream: Option<stream::StreamLoad>,
        playlist_edit: Option<Edit>,
    ) {
        let capture = CaptureReply::for_command(&command);
        let shuffled = self
            .playlist_shuffle
            .expected(self.playback.playlist_shuffled);
        let mut plan = match command.plan_with_playlist_shuffle(&self.playback, shuffled) {
            Ok(plan) => plan,
            Err(error) => {
                if capture == Some(CaptureReply::Snapshot) {
                    self.finish_frame_request();
                }
                record_notice(&mut self.playback, NoticeSeverity::Error, error.to_string());
                self.mark_changed();
                return;
            }
        };
        if self.retain_subtitle_cycles(&mut plan.commands) {
            return;
        }
        self.prepare_matched_subtitle(&command);
        if matches!(command, Command::TogglePause)
            && self.media_generation_is_current(self.playback.generation)
            && self.expects_arrow_speed()
        {
            plan.commands
                .insert(0, ["set", "speed", "1"].map(str::to_owned).into());
        }
        if let Command::SetPauseWhenOpen(pause) = &command
            && self.playback.pause_when_open != *pause
        {
            // Changing the policy must leave the current playback state alone.
            self.playback.pause_when_open = *pause;
            if *pause {
                self.install_playlist_end_hook(handle);
            }
            self.mark_changed();
        }
        if let Command::VideoAspect(aspect) = &command {
            // The requested aspect remains visible across failure and source replacement.
            self.playback.video_aspect.clone_from(aspect);
            self.playback.aspect_requests = self.playback.aspect_requests.wrapping_add(1);
            self.mark_changed();
        }
        let changes_pause = changes_pause(&command);
        if changes_pause {
            self.seek_feedback.playback_transition();
        }
        let starts_media = command.replaces_media() || plan.resume_on_load.is_some();
        if starts_media {
            self.stream = None;
        }
        if starts_media || changes_pause {
            self.load_resume.cancel();
        }
        let playlist_edit = playlist_edit.or_else(|| Edit::for_open(&command));
        if let Err(error) = self.issue_plan(handle, command, plan, stream, playlist_edit) {
            if capture == Some(CaptureReply::Material) {
                diagnostic!("Could not request a Windows video material frame: {error}");
            } else {
                record_notice(&mut self.playback, NoticeSeverity::Error, error);
                self.mark_changed();
            }
            if capture == Some(CaptureReply::Snapshot) {
                self.finish_frame_request();
            }
        }
    }

    fn issue(&mut self, handle: &Handle, args: &[String], kind: ReplyKind) -> Result<(), String> {
        let prefix_len = mpv_command_prefix_len(args);
        let command = &args[prefix_len..];
        let changes_media = changes_media(command);
        let changes_watch_later = match command.first().map(String::as_str) {
            Some("write-watch-later-config" | "delete-watch-later-config") => true,
            // Native replacement saves the outgoing file according to mpv's policy.
            Some("loadfile") => {
                self.active_entry.is_some()
                    && self.playback.save_position_on_quit != Some(false)
                    && command.get(2).is_none_or(|mode| mode == "replace")
            }
            _ => false,
        };
        let args: Vec<_> = args
            .iter()
            .map(|arg| CString::new(arg.as_str()))
            .collect::<Result<_, _>>()
            .map_err(|error| error.to_string())?;
        self.next_id += 1;
        let label = command_label(&args[prefix_len..]);
        handle
            .command(self.next_id, &args)
            .map_err(|error| format!("mpv {label}: {error}"))?;
        if matched_subtitle::changes_selection(command) {
            self.matched_subtitle = None;
        } else if kind == ReplyKind::MatchedSubtitle
            && let Some(selection) = &mut self.matched_subtitle
        {
            selection.attached(command, self.next_id);
        }
        if matches!(kind, ReplyKind::SpeedWrite { .. }) {
            self.speed_scroll.submitted(self.next_id);
        }
        if loop_mode::writes_loop(command) {
            self.loop_edits.submitted(self.next_id);
        }
        if !matches!(kind, ReplyKind::WindowProperty(..))
            && let Some(property) = WindowProperty::for_mpv_command(command)
        {
            self.submit_client_window_write(property);
        }
        self.playlist_shuffle.submitted(self.next_id, command);
        self.playlist_order.submitted(self.next_id, command);
        if changes_media
            || command
                .first()
                .is_some_and(|verb| matches!(verb.as_str(), "loadfile" | "loadlist"))
        {
            self.retire_stop();
        }
        if let [action, property, value] = &args[prefix_len..]
            && action.as_c_str() == c"set"
            && property.as_c_str() == c"volume-max"
        {
            // Match the volume policy sent through this FIFO before a later plugin write.
            self.volume_boost = value.as_c_str() == c"200";
        }
        self.pending.insert(
            self.next_id,
            PendingCommand {
                generation: self.playback.generation,
                label,
                kind,
                changes_media,
                changes_watch_later,
            },
        );
        Ok(())
    }

    fn volume_limit(&self) -> f64 {
        if self.volume_boost { 200.0 } else { 100.0 }
    }

    fn expects_arrow_speed(&self) -> bool {
        // A second control can arrive before libmpv replies to the previous speed write.
        self.pending
            .iter()
            .filter_map(|(&id, pending)| {
                if let ReplyKind::SpeedWrite { from_arrow } = pending.kind
                    && pending.generation == self.playback.generation
                {
                    Some((id, from_arrow))
                } else {
                    None
                }
            })
            .max_by_key(|&(id, _)| id)
            .map_or(self.speed_from_arrow, |(_, from_arrow)| from_arrow)
    }

    fn retire_stop(&mut self) {
        self.pending_stop = None;
        if self.playback.stopped_by.take().is_some() {
            self.mark_changed();
        }
    }
}

fn is_replacement(args: &[String]) -> bool {
    args.first().is_some_and(|verb| verb == "loadfile")
        && args.get(2).is_some_and(|mode| mode == "replace")
}

fn changes_media(args: &[String]) -> bool {
    let mut names = args.iter().map(String::as_str);
    match names.next() {
        Some("loadfile") => !matches!(names.nth(1), Some("append" | "insert-at" | "insert-next")),
        Some(
            "stop"
            | "playlist-next"
            | "playlist-prev"
            | "playlist-play-index"
            | "playlist-next-playlist"
            | "playlist-prev-playlist",
        ) => true,
        Some("set") => names.next() == Some("playlist-pos"),
        _ => false,
    }
}

fn changes_pause(command: &Command) -> bool {
    matches!(
        command,
        Command::TogglePause
            | Command::SetPaused(_)
            | Command::ControllerSpeed { resume: true, .. }
    )
}

fn writes_property(args: &[String], name: &str) -> bool {
    matches!(
        args,
        [verb, property, ..]
            if property == name
                && matches!(verb.as_str(), "set" | "add" | "multiply" | "cycle" | "cycle-values")
    )
}

// Keep diagnostics actionable without exposing media paths or arbitrary option values.
fn command_label(args: &[CString]) -> String {
    let command = args
        .first()
        .and_then(|arg| arg.to_str().ok())
        .unwrap_or("command");
    let target = (command == "set")
        .then(|| args.get(1).and_then(|arg| arg.to_str().ok()))
        .flatten();
    target.map_or_else(
        || command.to_owned(),
        |target| format!("{command} {target}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
                    changes_media: changes_media(&args),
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
