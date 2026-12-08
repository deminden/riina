//! Submit large playlist plans in groups paced by native command replies.
use super::{
    Command, Edit, EngineError, EventRef, Handle, Message, Pending, PlaylistInsertion, ReplyKind,
    WorkerState, folder_discovery,
    intent::{changes_media, changes_pause, is_replacement},
    playlist_order, script_input, seek_feedback, speed_scroll, stream, writes_property,
};
use crate::stream::{StreamAttempt, StreamStatus};
use riina_core::{
    CommandPlan, LoadResume,
    key_bindings::{mpv_command_prefix_len, mpv_command_suppresses_osd},
};
use serde_json::Value;
use std::{time::Instant, vec::IntoIter};

// Leave room for playback events and for unrelated native requests.
const PLAYLIST_CHUNK: usize = 64;

pub(super) fn waits_for_playlist(message: &Message) -> bool {
    !matches!(
        message,
        Message::Wake
            | Message::Intent(
                Command::Volume(_)
                    | Command::AdjustVolume { .. }
                    | Command::ToggleMute
                    | Command::SetMuted(_)
            )
    )
}

pub(super) struct Plan {
    command: Command,
    steps: IntoIter<Vec<String>>,
    resume_on_load: Option<LoadResume>,
    stream: Option<stream::StreamLoad>,
    stream_attempt: Option<StreamAttempt>,
    edit: Option<Edit>,
    feedback_started: bool,
    sequence: u64,
    first_reply: u64,
    issued: u64,
    awaiting: u64,
    failure: Option<EngineError>,
    pub(super) client: Option<Pending>,
}

impl Plan {
    fn submit(
        &mut self,
        worker: &mut WorkerState,
        handle: &Handle,
        limit: usize,
    ) -> Result<(), String> {
        self.first_reply = worker.next_id + 1;
        if self.sequence == 0 {
            self.sequence = self.first_reply;
        }
        self.issued = 0;
        for _ in 0..limit.min(self.steps.len()) {
            if let Some(args) = self.steps.next() {
                worker.issue_step(handle, self, args)?;
                self.issued += 1;
                self.awaiting += 1;
            }
        }
        Ok(())
    }

    fn finish_feedback(&mut self, worker: &mut WorkerState) {
        if self.feedback_started {
            self.feedback_started = false;
            if let Some(feedback) = worker.playlist_edits.finish_submission(self.sequence) {
                worker.publish_playlist_feedback(feedback);
            }
        }
    }

    pub(super) fn replied(&mut self, event: &EventRef<'_>) {
        let id = event.userdata();
        if !(self.first_reply..self.first_reply + self.issued).contains(&id) {
            return;
        }
        self.awaiting -= 1;
        if event.failed() && self.failure.is_none() {
            self.failure = event.client_reply().err();
        }
    }

    fn reply_to_client(&mut self, result: Result<Value, EngineError>) {
        if let Some(client) = self.client.take() {
            let result = if client.deadline > Instant::now() {
                result
            } else {
                Err(EngineError::ClientTimeout)
            };
            // The requester may have stopped waiting; the reply then has no recipient.
            let _ = client.reply.send(result);
        }
    }
}

impl WorkerState {
    pub(super) fn issue_plan(
        &mut self,
        handle: &Handle,
        command: Command,
        plan: CommandPlan,
        stream: Option<stream::StreamLoad>,
        edit: Option<Edit>,
    ) -> Result<(), String> {
        if matches!(&command, Command::OpenShuffledPlaylist(paths) if paths.len() == 1) {
            self.install_playlist_end_hook(handle);
        }
        let paced = plan.commands.len() > PLAYLIST_CHUNK
            && plan.commands.iter().any(|args| {
                playlist_order::changes_playlist(&args[mpv_command_prefix_len(args)..])
            });
        let mut plan = Plan {
            command,
            steps: plan.commands.into_iter(),
            resume_on_load: plan.resume_on_load,
            stream_attempt: stream.as_ref().map(stream::StreamLoad::attempt),
            stream,
            edit,
            feedback_started: false,
            sequence: 0,
            first_reply: 0,
            issued: 0,
            awaiting: 0,
            failure: None,
            client: None,
        };
        if paced {
            if self.playlist_submission.is_some() {
                return Err("A playlist edit is already being submitted".into());
            }
            self.playlist_submission = Some(plan);
            return Ok(());
        }
        let result = plan.submit(self, handle, usize::MAX);
        plan.finish_feedback(self);
        result
    }

    pub(super) fn advance_playlist_submission(&mut self, handle: &Handle) {
        if self
            .playlist_submission
            .as_ref()
            .is_none_or(|plan| plan.awaiting != 0)
        {
            return;
        }
        let Some(mut plan) = self.playlist_submission.take() else {
            return;
        };
        if let Some(attempt) = &plan.stream_attempt
            && attempt.status() == StreamStatus::Cancelled
        {
            if plan.stream.is_some()
                && self.active_entry.is_none()
                && self.playback.playlist.is_empty()
                && self.media_generation_is_current(self.playback.generation)
            {
                self.record_cancelled_open(attempt.id());
            }
            plan.steps = Vec::new().into_iter();
            self.playlist_edits.retire_open();
        }
        if plan.failure.is_none()
            && let Err(message) = plan.submit(self, handle, PLAYLIST_CHUNK)
        {
            self.report_playlist_order_error(message.clone());
            plan.failure = Some(EngineError::Native {
                call: "playlist command submission",
                message,
            });
        }
        if plan.failure.is_some() || plan.steps.len() == 0 {
            plan.finish_feedback(self);
            if plan.awaiting == 0 {
                let result = plan.failure.take().map_or(Ok(Value::Null), Err);
                plan.reply_to_client(result);
                return;
            }
        }
        self.playlist_submission = Some(plan);
    }

    pub(super) fn retire_playlist_submission(&mut self) {
        if let Some(mut plan) = self.playlist_submission.take() {
            plan.reply_to_client(Err(EngineError::QueueFull));
        }
    }

    /// Track a step that replaces the current file: its stream, sibling scan and playlist kind.
    fn submitted_replacement(&mut self, command: &Command, stream: Option<stream::StreamLoad>) {
        if let Some(stream) = stream {
            self.stream = Some(stream.for_reply(self.next_id));
        }
        self.folder_discovery.submitted(self.next_id, command);
        self.playback.folder_discovery_allowed = false;
        let explicit = matches!(command, Command::OpenPlaylist(_));
        if self.playback.explicit_playlist != explicit {
            self.playback.explicit_playlist = explicit;
            self.mark_changed();
        }
    }

    fn issue_step(
        &mut self,
        handle: &Handle,
        plan: &mut Plan,
        mut args: Vec<String>,
    ) -> Result<(), String> {
        let command = &plan.command;
        let is_auto_seek = matches!(
            command,
            Command::SeekWithType {
                seek_type: riina_core::control_preferences::SeekType::Auto,
                ..
            }
        );
        let prefix_len = mpv_command_prefix_len(&args);
        let mut reply = ReplyKind::for_command(command, args.get(prefix_len).map(String::as_str));
        if let (Command::Volume(volume) | Command::RestoreVolume(volume), [_, _, value]) =
            (command, args.as_mut_slice())
        {
            let capped = volume.min(self.volume_limit());
            *value = capped.to_string();
            if matches!(command, Command::Volume(_)) {
                reply = ReplyKind::RememberVolume(capped);
            }
        }
        if let (Command::OpenMediaLink(link), [action, property, value]) =
            (command, args.as_mut_slice())
            && action == "set"
            && property == "volume"
            && let Some(volume) = link.volume
        {
            *value = volume.min(self.volume_limit()).to_string();
        }
        let rewriting_seek = is_auto_seek && args.get(prefix_len).is_some_and(|arg| arg == "seek");
        let navigation = seek_feedback::navigation(&args[prefix_len..], &self.playback);
        if rewriting_seek && args.len() >= prefix_len + 3 {
            args[prefix_len + 2] = self.auto_seek.flags().into();
        } else if navigation {
            self.auto_seek.interrupt_measurement();
        }
        if command.restarts_decoder() {
            self.seek_feedback.clear();
            self.auto_seek.interrupt_measurement();
        }
        let (prefixes, action) = args.split_at(prefix_len);
        if speed_scroll::writes_speed(action) {
            reply = ReplyKind::SpeedWrite {
                from_arrow: matches!(command, Command::ControllerSpeed { speed, .. } if *speed != 1.0),
            };
        }
        let reporting_edit = plan
            .edit
            .filter(|edit| action.first().is_some_and(|verb| edit.tracks(verb)));
        let replaces_file = is_replacement(action);
        if let Some(edit) = reporting_edit {
            let lead = replaces_file && matches!(edit, Edit::OpenGroup);
            reply = ReplyKind::PlaylistEdit {
                batch: plan.sequence,
                lead,
            };
        }
        self.issue(handle, &args, reply)?;
        if let Command::Stop(Some(request)) = command
            && matches!(
                action.first().map(String::as_str),
                Some("stop" | "playlist-clear")
            )
        {
            self.pending_stop = Some((self.next_id, *request));
        }
        if action.first().is_some_and(|verb| verb == "loadfile")
            && matches!(
                command,
                Command::InsertPlaylistTrack {
                    make_current: true,
                    ..
                }
            )
        {
            self.playlist_insertion = Some(PlaylistInsertion::Submitted(self.next_id));
        }
        if script_input::changes_statistics(action) {
            self.script_input.schedule();
        }
        if let [verb, property, device] = action
            && verb == "set"
            && property == "audio-device"
        {
            // A reply can arrive before the new audio-device observation.
            self.pending_audio_change = Some((self.next_id, device.clone()));
        }
        let changes_media = changes_media(action);
        if changes_media {
            if let Some(policy) = plan.resume_on_load.filter(|_| {
                replaces_file
                    || matches!(
                        action[0].as_str(),
                        "playlist-play-index" | "playlist-next" | "playlist-prev"
                    )
            }) {
                self.load_resume.submit(self.next_id, policy);
            } else {
                self.load_resume.cancel();
            }
        } else if writes_property(action, "pause") {
            self.load_resume.cancel();
        }
        if changes_media || action.first().is_some_and(|verb| verb == "playlist-clear") {
            self.playlist_edits.retire_open();
            self.playlist_insertion = None;
        }
        if let Some(edit) = reporting_edit {
            if !plan.feedback_started {
                self.playlist_edits
                    .begin(plan.sequence, edit, self.playback.generation);
                plan.feedback_started = true;
            }
            self.playlist_edits.submitted(plan.sequence);
        }
        if changes_media || changes_pause(command) {
            self.playlist_end.disarm_pause();
        }
        if command.replaces_media() && replaces_file {
            self.submitted_replacement(command, plan.stream.take());
        }
        if matches!(
            action.first().map(String::as_str),
            Some("stop" | "playlist-clear")
        ) {
            // Clearing the queue also retires any sibling scan still in flight.
            self.folder_discovery = folder_discovery::FolderDiscovery::default();
            self.playback.folder_discovery_allowed = false;
        }
        self.track_shuffled_open_step(command, action);
        if rewriting_seek {
            self.auto_seek.submitted(self.next_id);
        }
        if navigation {
            if mpv_command_suppresses_osd(prefixes) {
                self.seek_feedback.clear();
            } else {
                self.seek_feedback.submitted(self.next_id);
            }
        }
        Ok(())
    }
}
