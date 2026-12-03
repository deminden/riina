//! Apply native command acknowledgements to the generations that own them.
use super::{EventRef, WorkerState};
use crate::{
    pending::{CaptureReply, PendingCommand, ReplyKind},
    playlist_feedback::Reply as EditReply,
    record_notice,
};
use riina_core::{CapturedFrame, FileFeedback, NoticeSeverity, Phase};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

impl WorkerState {
    pub(super) fn on_command_reply(&mut self, event: &EventRef<'_>) -> Option<u64> {
        static NEXT_VOLUME_REVISION: AtomicU64 = AtomicU64::new(1);
        let id = event.userdata();
        let failed = event.failed();
        let loaded_entry = || (!failed).then(|| event.loaded_entry()).flatten();
        if let Some((stop_id, request)) = self.pending_stop
            && stop_id == id
        {
            self.pending_stop = None;
            if !failed {
                // An idle core has no file left to emit END_FILE after the clear.
                if self.playback.idle_for_finalization() {
                    self.playback.phase = Phase::Stopped;
                    self.clear_active_file();
                }
                if self.playback.file_feedback == FileFeedback::StoppedByEngine {
                    self.playback.file_feedback = FileFeedback::Idle;
                }
                self.playback.stopped_by = Some(request);
                self.mark_changed();
            }
        }
        if self.folder_discovery.awaits(id) {
            self.folder_discovery.replied(loaded_entry());
            if self.folder_discovery.take_for(self.active_entry) {
                self.playback.folder_discovery_allowed = true;
            }
        }
        if self.load_resume.awaits_reply(id) {
            self.load_resume
                .replied(if failed { Err(()) } else { Ok(loaded_entry()) });
        }
        self.seek_feedback.replied(id, failed);
        if failed {
            self.auto_seek.failed(id);
        }
        let pending = self.pending.remove(&id)?;
        // Playlist edits survive changes to the active file's generation.
        if let Some(enabled) = self.playlist_shuffle.replied(id, failed) {
            self.playback.playlist_shuffled = enabled;
        }
        if pending.changes_watch_later && !failed {
            // The file effect survives a media change. A reply confirms the
            // attempt completed, so readers still need to check the disk.
            self.watch_later_changed();
        }
        if let ReplyKind::PlaylistEdit { batch, lead } = pending.kind {
            let reply = if lead {
                EditReply::Lead(loaded_entry())
            } else {
                EditReply::Entry(!failed)
            };
            if let Some(feedback) = self.playlist_edits.reply(batch, reply) {
                self.publish_playlist_feedback(feedback);
            }
        }
        if !pending.belongs_to(&self.playback) {
            return None;
        }
        if pending.kind == ReplyKind::Capture(CaptureReply::Snapshot) {
            self.finish_frame_request();
        }
        if let ReplyKind::AudioEqualizer(revision) = pending.kind {
            self.audio_equalizer_writes.finished(revision);
        }
        if let ReplyKind::WindowProperty(property, revision) = pending.kind {
            self.window_writes(property).desktop.finished(revision);
        }
        if failed {
            self.on_failed_reply(event, pending);
            return None;
        }
        match pending.kind {
            ReplyKind::Plain
            | ReplyKind::AudioEqualizer(_)
            | ReplyKind::WindowProperty(..)
            | ReplyKind::PlaylistEdit { .. }
            | ReplyKind::QuietNavigation
            | ReplyKind::TrackAttachment(_)
            | ReplyKind::MatchedSubtitle => {}
            ReplyKind::SpeedWrite { from_arrow } => self.speed_from_arrow = from_arrow,
            ReplyKind::ChapterSelection { index, start } => {
                self.publish_chapter_feedback(id, index, start);
            }
            ReplyKind::FilterEdit(change) => {
                if self.accepts_media_intent(pending.generation)
                    && self
                        .playback
                        .filter_feedback
                        .as_ref()
                        .is_none_or(|old| old.sequence < id)
                {
                    self.playback.filter_feedback = Some(riina_core::FilterFeedback {
                        sequence: id,
                        change,
                    });
                    self.mark_changed();
                }
            }
            ReplyKind::RememberVolume(level) => {
                self.remember_volume(NEXT_VOLUME_REVISION.fetch_add(1, Ordering::Relaxed), level);
            }
            ReplyKind::RememberAdjustedVolume => {
                return Some(NEXT_VOLUME_REVISION.fetch_add(1, Ordering::Relaxed));
            }
            ReplyKind::Screenshot { path } => {
                if let Some(path) = path.or_else(|| event.screenshot_filename()) {
                    self.complete_screenshot(pending.generation, path);
                } else {
                    record_notice(
                        &mut self.playback,
                        NoticeSeverity::Error,
                        "Screenshot completed without a saved filename".into(),
                    );
                }
            }
            ReplyKind::Capture(kind) => self.on_capture_reply(event, kind, pending.generation),
        }
        None
    }

    pub(super) fn complete_screenshot(&mut self, generation: u64, path: String) {
        let sequence = self.playback.completed_screenshots.wrapping_add(1);
        self.playback.completed_screenshots = sequence;
        let completion = riina_core::screenshot::Completion {
            generation,
            sequence,
            path,
        };
        if generation == self.playback.generation {
            self.playback.latest_screenshot = Some(completion.clone());
        }
        self.screenshot_completions.push(completion);
        self.mark_changed();
    }

    pub(super) fn publish_open_feedback(&mut self) {
        if matches!(
            self.playback.phase,
            Phase::Playing | Phase::Paused | Phase::Buffering
        ) && matches!(self.playback.file_feedback, FileFeedback::Restarted(_))
            && let Some(feedback) = self
                .playlist_edits
                .ready_open(self.active_entry, self.playback.generation)
        {
            self.publish_playlist_feedback(feedback);
        }
    }

    fn publish_chapter_feedback(&mut self, sequence: u64, index: usize, start: f64) {
        if let Some(chapter) = self.playback.chapters.get(index)
            && chapter.time.to_bits() == start.to_bits()
            && self
                .playback
                .chapter_feedback
                .as_ref()
                .is_none_or(|old| old.sequence < sequence)
        {
            self.playback.chapter_feedback = Some(riina_core::ChapterFeedback {
                sequence,
                title: chapter.title.as_deref().map_or_else(
                    || Arc::from(chapter.display_title(index).as_ref()),
                    Arc::from,
                ),
            });
            self.mark_changed();
        }
    }

    pub(super) fn publish_playlist_feedback(&mut self, feedback: riina_core::PlaylistFeedback) {
        if feedback.generation == self.playback.generation
            && self
                .playback
                .playlist_feedback
                .is_none_or(|old| old.sequence < feedback.sequence)
        {
            self.playback.playlist_feedback = Some(feedback);
        }
    }

    fn on_failed_reply(&mut self, event: &EventRef<'_>, pending: PendingCommand) {
        match pending.kind {
            ReplyKind::TrackAttachment(_)
            | ReplyKind::MatchedSubtitle
            | ReplyKind::QuietNavigation => {
                if let ReplyKind::TrackAttachment(kind) = pending.kind
                    && self.accepts_media_intent(pending.generation)
                    && !self.playback.idle_active
                {
                    self.playback.track_attachment_failure =
                        Some(riina_core::TrackAttachmentFailure {
                            sequence: event.userdata(),
                            kind,
                        });
                }
                // Manual attachments have their own alert. Automatic matches and
                // unavailable relative navigation only log the native error.
                if let Some(error) = event.error() {
                    diagnostic!("mpv {}: {error}", pending.label);
                }
            }
            ReplyKind::Capture(CaptureReply::Material) => {
                let reason = event
                    .error()
                    .unwrap_or_else(|| format!("mpv error {}", event.error_code()));
                diagnostic!("Could not capture the Windows video material frame: {reason}");
            }
            ReplyKind::Capture(_) => {}
            ReplyKind::Plain
            | ReplyKind::AudioEqualizer(_)
            | ReplyKind::WindowProperty(..)
            | ReplyKind::RememberVolume(_)
            | ReplyKind::RememberAdjustedVolume
            | ReplyKind::SpeedWrite { .. }
            | ReplyKind::PlaylistEdit { .. }
            | ReplyKind::ChapterSelection { .. }
            | ReplyKind::FilterEdit(_)
            | ReplyKind::Screenshot { .. } => {
                if let Some(error) = event.error() {
                    let message = format!("mpv {}: {error}", pending.label);
                    record_notice(&mut self.playback, NoticeSeverity::Error, message);
                }
            }
        }
    }

    pub(super) fn finish_frame_request(&mut self) {
        let finished = &mut self.playback.finished_frame_capture_requests;
        *finished = finished.wrapping_add(1);
        self.mark_changed();
    }

    fn on_capture_reply(&mut self, event: &EventRef<'_>, kind: CaptureReply, generation: u64) {
        let material = kind == CaptureReply::Material;
        match event.frame() {
            None if material => {
                diagnostic!("mpv returned no result data for the Windows video material frame")
            }
            None => diagnostic!("mpv returned no frame for an asynchronous frame capture"),
            Some(Err(error)) if material => {
                diagnostic!("Could not decode the Windows video material frame: {error}")
            }
            Some(Err(error)) => {
                diagnostic!("Could not copy an asynchronous frame capture: {error}")
            }
            Some(Ok(frame)) => {
                let frame = if material {
                    match frame.downsample_to_fit(320, 180) {
                        Ok(frame) => frame,
                        Err(error) => {
                            diagnostic!("Could not reduce an asynchronous material frame: {error}");
                            return;
                        }
                    }
                } else {
                    frame
                };
                self.store_capture(kind, frame, generation);
            }
        }
    }

    fn store_capture(&mut self, kind: CaptureReply, frame: CapturedFrame, generation: u64) {
        let state = &mut self.playback;
        let slot = match kind {
            CaptureReply::Snapshot => {
                state.captured_frame.store(frame, None, None, None);
                return;
            }
            CaptureReply::OutgoingTransition => {
                state
                    .transition_frame
                    .store(frame, Some(generation), None, Some(Instant::now()));
                return;
            }
            CaptureReply::IncomingTransition => &mut state.incoming_transition_frame,
            CaptureReply::Material => &mut state.material_frame,
        };
        slot.store(
            frame,
            Some(state.generation),
            state.position,
            Some(Instant::now()),
        );
    }
}
