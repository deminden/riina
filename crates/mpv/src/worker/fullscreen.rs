//! Acknowledge the last desktop fullscreen write with the observed engine flag.

use super::{Command, EventRef, Handle, MpvPropertyFormat, Operation, ReplyKind, WorkerState};
use crate::{ffi::event_id, record_notice};
use riina_core::NoticeSeverity;

impl WorkerState {
    pub(super) fn write_fullscreen(&mut self, handle: &Handle, enabled: bool, revision: u64) {
        let command = Command::SetWindowFullscreen { enabled, revision };
        let result = command
            .mpv_args()
            .map_err(|error| error.to_string())
            .and_then(|args| self.issue(handle, &args, ReplyKind::WindowFullscreen(revision)));
        if let Err(message) = result {
            self.fullscreen_writes.finished(revision);
            record_notice(&mut self.playback, NoticeSeverity::Error, message);
            self.mark_changed();
        }
    }

    pub(super) fn read_settled_fullscreen(&mut self, handle: &Handle) {
        let Some(revision) = self
            .fullscreen_writes
            .due(self.playback.fullscreen_write_settled)
        else {
            return;
        };
        self.next_id += 1;
        let property = Operation::Read {
            name: c"fullscreen".to_owned(),
            format: MpvPropertyFormat::Flag,
        };
        match handle.request_property(self.next_id, &property) {
            Ok(()) => self.fullscreen_writes.reading(self.next_id, revision),
            Err(error) => {
                record_notice(&mut self.playback, NoticeSeverity::Error, error.to_string());
                self.playback.fullscreen_write_settled = revision;
                self.mark_changed();
            }
        }
    }

    pub(super) fn finish_fullscreen_read(&mut self, event: &EventRef<'_>) -> bool {
        if event.id() != event_id::GET_PROPERTY_REPLY {
            return false;
        }
        let Some(revision) = self.fullscreen_writes.replied(event.userdata()) else {
            return false;
        };
        if let Some(revision) = revision {
            match event.client_reply() {
                Ok(value) => self.playback.window_fullscreen = value.as_bool(),
                Err(error) => {
                    record_notice(&mut self.playback, NoticeSeverity::Error, error.to_string());
                }
            }
            self.playback.fullscreen_write_settled = revision;
            self.mark_changed();
        }
        true
    }
}
