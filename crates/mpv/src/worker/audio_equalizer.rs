//! Confirm the final filter curve after all received equalizer writes settle.
use super::{Command, EventRef, Handle, Operation, ReplyKind, WorkerState};
use crate::{MpvPropertyFormat, ffi::event_id, properties::apply_audio_filters};
use riina_core::NoticeSeverity;

impl WorkerState {
    pub(super) fn write_audio_equalizer(
        &mut self,
        handle: &Handle,
        gains: [f64; 10],
        revision: u64,
    ) {
        let result = Command::AudioEqualizer(gains)
            .plan(&self.playback)
            .map_err(|error| error.to_string())
            .and_then(|plan| {
                let [args] = plan.commands.as_slice() else {
                    return Err("An equalizer edit must submit one native command".into());
                };
                self.issue(handle, args, ReplyKind::AudioEqualizer(revision))
            });
        if let Err(message) = result {
            self.audio_equalizer_writes.finished(revision);
            crate::record_notice(&mut self.playback, NoticeSeverity::Error, message);
            self.mark_changed();
        }
    }

    pub(super) fn read_settled_audio_equalizer(&mut self, handle: &Handle) {
        let writes = &mut self.audio_equalizer_writes;
        let Some(revision) = writes.due(self.playback.audio_equalizer_settled) else {
            return;
        };
        self.next_id += 1;
        let operation = Operation::Read {
            name: c"af".to_owned(),
            format: MpvPropertyFormat::Node,
        };
        match handle.request_property(self.next_id, &operation) {
            Ok(()) => writes.reading(self.next_id, revision),
            Err(error) => {
                crate::record_notice(&mut self.playback, NoticeSeverity::Error, error.to_string());
                self.playback.audio_equalizer_settled = revision;
                self.mark_changed();
            }
        }
    }

    pub(super) fn finish_audio_equalizer_read(&mut self, event: &EventRef<'_>) -> bool {
        if event.id() != event_id::GET_PROPERTY_REPLY {
            return false;
        }
        let Some(revision) = self.audio_equalizer_writes.replied(event.userdata()) else {
            return false;
        };
        if let Some(revision) = revision {
            let result = event
                .client_reply()
                .map_err(|error| error.to_string())
                .and_then(|value| apply_audio_filters(&mut self.playback, value));
            if let Err(message) = result {
                crate::record_notice(&mut self.playback, NoticeSeverity::Error, message);
            }
            self.playback.audio_equalizer_settled = revision;
            self.mark_changed();
        }
        true
    }
}
