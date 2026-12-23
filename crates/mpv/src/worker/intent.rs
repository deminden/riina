//! Plan and submit playback commands on the native event thread.
use super::{Handle, WorkerState, loop_mode, matched_subtitle, record_notice, stream};
use crate::{
    EngineError,
    pending::{CaptureReply, PendingCommand, ReplyKind, WindowProperty},
    playlist_feedback::Edit,
};
use riina_core::{
    Command, NoticeSeverity,
    key_bindings::{MpvInputOwner, mpv_command_prefix_len},
};
use std::ffi::CString;

impl WorkerState {
    pub(super) fn handle_intent(&mut self, handle: &Handle, command: Command) {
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

    pub(super) fn read_before_intent(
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

    pub(super) fn handle_intent_with_stream(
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
        if let Command::SetHdrEnabledWithIcc {
            load_icc_profile, ..
        } = &command
        {
            self.playback.skip_icc_profile = !load_icc_profile;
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

    pub(super) fn issue(
        &mut self,
        handle: &Handle,
        args: &[String],
        kind: ReplyKind,
    ) -> Result<(), String> {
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
}

pub(super) fn is_replacement(args: &[String]) -> bool {
    args.first().is_some_and(|verb| verb == "loadfile")
        && args.get(2).is_some_and(|mode| mode == "replace")
}

pub(super) fn changes_media(args: &[String]) -> bool {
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

pub(super) fn changes_pause(command: &Command) -> bool {
    matches!(
        command,
        Command::TogglePause
            | Command::SetPaused(_)
            | Command::ControllerSpeed { resume: true, .. }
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
