//! Drive native events and publish their effects through the worker state.
use super::{
    AutoSeek, Command, EventRef, Handle, Message, Operation, PlaylistInsertion, ReplyKind,
    WorkerState, folder_discovery, loop_mode, playlist_end, playlist_shuffle, record_notice,
    script_input, speed_scroll, stream,
};
use crate::{
    MpvPropertyFormat,
    ffi::{end_reason, event_id},
};
use riina_core::{NoticeSeverity, Phase, RememberedVolume, VideoParameters, color_output::Surface};
use std::{
    sync::{Arc, mpsc::SyncSender},
    time::Instant,
};

/// Primaries and transfer, once libmpv has read both.
fn source_colors(video: &VideoParameters) -> Option<(String, String)> {
    video.primaries.clone().zip(video.gamma.clone())
}

impl WorkerState {
    pub(super) fn drain_events(&mut self, handle: &mut Handle, wake: &SyncSender<Message>) -> bool {
        if self.playback.engine_shutdown {
            return false;
        }
        while let Some(event) = handle.wait() {
            if event.id() == event_id::SHUTDOWN {
                self.playback.engine_shutdown = true;
                self.playback.phase = Phase::Stopped;
                if let Some(name) = event.name() {
                    self.playback
                        .record_mpv_event(Arc::from(name.to_string_lossy().as_ref()));
                }
                return false;
            }
            if script_input::Watch::is_reply(&event) {
                if self.script_input.apply_reply(&event, &mut self.playback) {
                    self.mark_changed();
                }
                continue;
            }
            if let Some(super::stream::AuthenticationReply {
                hook,
                entry,
                failed,
            }) = self.stream_auth.take_reply(&event)
            {
                self.finish_stream_auth(handle, hook, entry, failed);
                continue;
            }
            if let Some(result) = self.take_filter_read(&event) {
                self.finish_filter_read(handle, result);
                continue;
            }
            if self.finish_audio_equalizer_read(&event) || self.finish_window_property_read(&event)
            {
                continue;
            }
            if self.finish_matched_subtitle_read(&event) {
                continue;
            }
            if let Some(result) = self.take_loop_mode_read(&event) {
                self.finish_loop_mode_read(handle, result);
                continue;
            }
            if self.take_playlist_order_reply(&event) {
                continue;
            }
            if let Some((fraction, result)) = self.speed_scroll.take_read(&event) {
                let client = self.client_requests.remove(&event.userdata());
                self.finish_scroll_speed(handle, fraction, result, client);
                continue;
            }
            if let Some(result) = self.subtitle_catalog_reply(&event) {
                self.finish_subtitle_reload(handle, result);
                continue;
            }
            if self.finish_adjusted_volume_read(&event) {
                continue;
            }
            if self.deliver_native_reply(&event) {
                continue;
            }
            // Native events update playback, retained plugin history, or both.
            self.mark_changed();
            let name = self.event_names.entry(event.id()).or_insert_with(|| {
                // Own the cached names since snapshots can outlive the loaded library.
                event
                    .name()
                    .map(|name| Arc::from(name.to_string_lossy().as_ref()))
            });
            let name = name.clone();
            if let Some(id) = event.hook_id() {
                let slot = event.userdata();
                if slot == stream::AUTH_HOOK_SLOT {
                    self.authenticate_stream(handle, id);
                } else if slot == playlist_end::HOOK_SLOT {
                    self.after_playlist_end(handle, id);
                } else {
                    self.hooks.receive(handle, id, slot, wake);
                }
            } else if event.id() == event_id::FILE_LOADED {
                self.on_file_loaded();
            } else if event.id() == event_id::PLAYBACK_RESTART {
                self.on_playback_restarted(handle);
            } else if event.id() == event_id::QUEUE_OVERFLOW {
                // A queue overflow only updates state; no request is waiting on it.
                let _ = self.on_event(&event);
                self.continue_stream_auth(handle);
                self.release_playlist_end_hook(handle);
            } else {
                let command_reply =
                    (event.id() == event_id::COMMAND_REPLY).then(|| event.userdata());
                let failed = event.failed();
                if failed
                    && self
                        .pending_audio_change
                        .as_ref()
                        .is_some_and(|(id, _)| Some(*id) == command_reply)
                {
                    self.pending_audio_change = None;
                }
                let adjusted_volume = self.on_event(&event);
                if let Some(revision) = adjusted_volume {
                    self.read_adjusted_volume(handle, revision);
                }
                if let Some(id) = command_reply {
                    if failed {
                        self.reject_matched_subtitle(id);
                    }
                    self.filter_edits.edit_replied(id);
                    if let Some(reload) = &mut self.subtitle_reload {
                        reload.replied(id, failed);
                    }
                    self.finish_playlist_end_action(handle, id);
                }
            }
            if let Some(name) = name {
                self.playback.record_mpv_event(name);
            }
        }
        if let Some(PlaylistInsertion::Confirmed(id)) = self.playlist_insertion
            && self.playback.playlist.iter().any(|entry| entry.id == id)
        {
            self.playlist_insertion = None;
            self.handle_intent(handle, Command::SelectPlaylistId(id));
        }
        self.convert_new_source(handle);
        self.advance_filter_edits(handle);
        self.advance_subtitle_reload(handle);
        self.advance_matched_subtitle(handle);
        self.read_settled_audio_equalizer(handle);
        self.read_settled_window_properties(handle);
        true
    }

    /// Give a native surface the source's target as soon as its colors are known,
    /// so that the first picture rarely shows with the previous target.
    fn convert_new_source(&mut self, handle: &mut Handle) {
        let output = self.playback.color_output;
        if !matches!(output.surface, Surface::Native(_)) {
            return;
        }
        let Some(source) = self.playback.color_source().and_then(source_colors) else {
            return;
        };
        if self.converted_source.as_ref() != Some(&source) {
            self.converted_source = Some(source);
            self.handle_intent(handle, Command::SetColorOutput(output));
        }
    }

    fn subtitle_catalog_reply(
        &self,
        event: &EventRef<'_>,
    ) -> Option<Result<serde_json::Value, crate::EngineError>> {
        (event.id() == event_id::GET_PROPERTY_REPLY
            && self
                .subtitle_reload
                .as_ref()
                .is_some_and(|batch| batch.reads_catalog(event.userdata())))
        .then(|| event.client_reply())
    }

    fn finish_adjusted_volume_read(&mut self, event: &EventRef<'_>) -> bool {
        if event.id() == event_id::GET_PROPERTY_REPLY
            && let Some((id, revision)) = self.adjusted_volume_read
            && id == event.userdata()
        {
            self.adjusted_volume_read = None;
            if let Ok(value) = event.client_reply()
                && let Some(level) = value.as_f64().filter(|value| value.is_finite())
            {
                self.remember_volume(revision, level.clamp(0.0, self.volume_limit()));
            }
            return true;
        }
        false
    }

    // Commands still need their normal playback feedback after the client reply.
    fn deliver_native_reply(&mut self, event: &EventRef<'_>) -> bool {
        match event.id() {
            event_id::COMMAND_REPLY | event_id::SET_PROPERTY_REPLY => {
                self.finish_client_window_write(event);
                self.playlist_order.replied(event.userdata());
                self.speed_scroll.replied(event.userdata());
                self.loop_edits.replied(event.userdata());
            }
            event_id::GET_PROPERTY_REPLY => {}
            _ => return false,
        }
        if event.id() == event_id::COMMAND_REPLY
            && let Some(plan) = &mut self.playlist_submission
        {
            plan.replied(event);
        }
        if let Some(pending) = self.client_requests.remove(&event.userdata())
            && pending.deadline > Instant::now()
        {
            // The requester may have stopped waiting; the reply then has no recipient.
            let _ = pending.reply.send(event.client_reply());
        }
        event.id() != event_id::COMMAND_REPLY
    }

    fn on_event(&mut self, event: &EventRef<'_>) -> Option<u64> {
        match event.id() {
            event_id::COMMAND_REPLY => {
                if matches!(self.playlist_insertion, Some(PlaylistInsertion::Submitted(id)) if id == event.userdata())
                {
                    // Resolve the returned ID against the observed queue after draining events.
                    self.playlist_insertion = if event.failed() {
                        None
                    } else {
                        event.loaded_entry().map(PlaylistInsertion::Confirmed)
                    };
                }
                self.on_stream_reply(event);
                return self.on_command_reply(event);
            }
            event_id::START_FILE => {
                self.subtitle_reload = None;
                self.speed_from_arrow = false;
                self.active_entry = event.started_entry();
                self.playlist_shuffle.file_started(self.active_entry);
                self.playlist_edits.file_started(self.active_entry);
                self.stream_auth.public_address = None;
                if let Some(load) = &self.stream
                    && let Some(entry) = self.active_entry
                    && load.superseded_by(entry)
                {
                    self.stream = None;
                }
                self.seek_pending = false;
                self.seek_feedback.clear();
                self.auto_seek = AutoSeek::default();
                self.playback.begin_load();
                self.converted_source = None;
                self.playback.active_playlist_entry = self.active_entry;
                self.playlist_insertion = None;
                self.playback.folder_discovery_allowed =
                    self.folder_discovery.take_for(self.active_entry);
                self.load_resume
                    .file_started(self.playback.generation, self.active_entry);
            }
            event_id::END_FILE => self.on_end_file(event),
            event_id::SEEK => {
                self.seek_pending = true;
                self.seek_feedback.started();
                self.auto_seek.seek_started(Instant::now());
            }
            event_id::PROPERTY_CHANGE => {
                self.apply_property_event(event);
            }
            event_id::QUEUE_OVERFLOW => {
                self.retire_stop();
                self.script_input.recover();
                self.stream = None;
                self.folder_discovery = folder_discovery::FolderDiscovery::default();
                self.playback.folder_discovery_allowed = false;
                self.client_requests.clear();
                self.recover_client_window_writes();
                self.playlist_edits.clear();
                self.playlist_order.recover();
                self.retire_playlist_submission();
                self.retire_filter_edits();
                self.subtitle_reload = None;
                self.pending
                    .retain(|_, reply| !matches!(reply.kind, ReplyKind::PlaylistEdit { .. }));
                self.adjusted_volume_read = None;
                self.pending_audio_change = None;
                self.speed_from_arrow = false;
                self.speed_scroll = speed_scroll::Scroll::default();
                self.loop_edits = loop_mode::Edits::default();
                self.load_resume.cancel();
                self.playlist_shuffle = playlist_shuffle::PlaylistShuffle::default();
                self.playback.playlist_shuffled = false;
                self.playlist_insertion = None;
                record_notice(
                    &mut self.playback,
                    NoticeSeverity::Error,
                    "The libmpv event queue overflowed; playback state may be incomplete".into(),
                );
            }
            _ => {}
        }
        None
    }

    fn apply_property_event(&mut self, event: &EventRef<'_>) {
        if let Some(name) = self.observers.get(&event.userdata()) {
            // The transport may have credentials that never belong in a
            // player snapshot or in the retained plugin event history.
            let value = self
                .stream_auth
                .public_address
                .as_ref()
                .filter(|_| self.stream_auth.protects(name))
                .map_or_else(
                    || event.plugin_property(),
                    |address| {
                        let value = serde_json::Value::String(address.clone());
                        let size = value.to_string().len();
                        Some((value, size))
                    },
                );
            if let Some((value, bytes)) = value {
                self.playback
                    .record_mpv_property(name.clone(), value, bytes);
            }
            return;
        }

        let console_open = self.playback.mpv_console_open;
        event.apply_property(&mut self.playback);
        if event.is_property(c"playlist") {
            self.playlist_order.observed();
        }
        if self.playback.idle_active && self.playback.phase == Phase::Failed {
            self.load_resume.became_idle();
        }
        if console_open != self.playback.mpv_console_open {
            self.script_input.schedule();
        }
    }

    fn read_adjusted_volume(&mut self, handle: &Handle, revision: u64) {
        // Read the native result of the relative adjustment, including its cap.
        self.next_id += 1;
        let read = Operation::Read {
            name: c"volume".to_owned(),
            format: MpvPropertyFormat::Number,
        };
        if handle.request_property(self.next_id, &read).is_ok() {
            self.adjusted_volume_read = Some((self.next_id, revision));
        }
    }

    pub(super) fn remember_volume(&mut self, revision: u64, level: f64) {
        if self
            .playback
            .remembered_volume
            .is_none_or(|old| old.revision < revision)
        {
            self.playback.remembered_volume = Some(RememberedVolume { revision, level });
            self.mark_changed();
        }
    }

    fn on_end_file(&mut self, event: &EventRef<'_>) {
        let Some(end) = event.end_file() else {
            return;
        };
        self.playlist_edits.file_ended(end);
        let stream = self.stream.take_if(|load| load.end(end));
        if self.active_entry != Some(end.playlist_entry_id) {
            return;
        }
        if self.playlist_shuffle.file_ended(end) {
            // The old shuffle applied only to the container entry.
            self.playback.playlist_shuffled = false;
        }
        let cancelled = stream.as_ref().filter(|load| load.cancelled());
        // mpv reports a playlist without entries as opened, although nothing can play.
        let empty_playlist =
            end.reason == end_reason::REDIRECT && end.playlist_insert_num_entries == 0;
        let failed = end.reason == end_reason::ERROR || empty_playlist;
        if failed && self.playback.phase == Phase::Loading && cancelled.is_none() {
            self.playback.file_feedback = riina_core::FileFeedback::OpenFailed {
                stream_attempt: stream.as_ref().map(stream::StreamLoad::attempt_id),
            };
        } else if end.reason == end_reason::STOP
            && self.playback.phase.has_loaded_file()
            && self.pending_stop.is_none()
            && self.playback.stopped_by.is_none()
        {
            // Native navigation can also end a file with STOP. The idle
            // observation and generation check decide whether it ended playback.
            self.playback.file_feedback = riina_core::FileFeedback::StoppedByEngine;
        }
        self.subtitle_reload = None;
        self.arm_end_pause(end.reason);
        self.active_entry = None;
        self.playback.folder_discovery_allowed = false;
        self.seek_pending = false;
        self.seek_feedback.clear();
        self.auto_seek.interrupt_measurement();
        if let Some(load) = cancelled {
            self.record_cancelled_open(load.attempt_id());
        } else {
            self.playback.phase = match end.reason {
                end_reason::EOF => Phase::Ended,
                _ if failed => Phase::Failed,
                _ => Phase::Stopped,
            };
        }
        if matches!(self.playback.phase, Phase::Stopped | Phase::Failed) {
            self.clear_active_file();
        }
        if cancelled.is_none()
            && end.error < 0
            && let Some(message) = event.end_error(end)
        {
            record_notice(&mut self.playback, NoticeSeverity::Error, message);
        } else if cancelled.is_none() && empty_playlist {
            record_notice(
                &mut self.playback,
                NoticeSeverity::Error,
                "The playlist is empty.".into(),
            );
        }
        // A manual open may skip an unreadable entry or redirect to a playlist.
        // Its temporary pause still belongs to the first playable successor.
        let continues =
            cancelled.is_none() && matches!(end.reason, end_reason::REDIRECT | end_reason::ERROR);
        self.load_resume
            .file_ended(self.playback.generation, continues);
    }

    pub(super) fn clear_active_file(&mut self) {
        self.playback.active_playlist_entry = None;
        self.playback.ab_loop_a = None;
        self.playback.ab_loop_b = None;
    }

    fn on_file_loaded(&mut self) {
        self.complete_open_stream();
        self.playlist_shuffle.file_loaded();
        self.playback.phase = Phase::Playing;
        self.load_resume.file_loaded(self.playback.generation);
    }

    fn on_playback_restarted(&mut self, handle: &Handle) {
        if self.playback.file_feedback == riina_core::FileFeedback::Loading {
            self.playback.file_feedback = riina_core::FileFeedback::Restarted(Instant::now());
            // mpv may remove a consumed resume file after FILE_LOADED.
            self.watch_later_changed();
        }
        // Only a preceding native SEEK distinguishes this from initial playback.
        if std::mem::take(&mut self.seek_pending) {
            self.playback.completed_seeks = self.playback.completed_seeks.wrapping_add(1);
            self.auto_seek.playback_restarted(Instant::now());
            if self.seek_feedback.completed() {
                let completed = &mut self.playback.completed_navigation_seeks;
                *completed = completed.wrapping_add(1);
            }
        }
        // With normal latency settings, mpv waits for the initial video frame
        // at its output before emitting this event. Audio-only media also emits it.
        if self
            .load_resume
            .playback_restarted(self.playback.generation, self.playback.pause_when_open)
        {
            let args = ["set".into(), "pause".into(), "no".into()];
            if let Err(error) = self.issue(handle, &args, ReplyKind::Plain) {
                record_notice(&mut self.playback, NoticeSeverity::Error, error);
            }
        }
    }
}
