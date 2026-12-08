//! Preserve command order across dependent native reads and writes.
use super::{EngineError, Message, WindowProperty, WorkerState, submission};
use riina_core::NoticeSeverity;

const MAX_DEFERRED_INTENTS: usize = 64;

impl WorkerState {
    pub(super) fn should_defer_intent(&self, message: &Message) -> bool {
        !matches!(message, Message::Wake)
            && (!self.deferred_intents.is_empty()
                || self.playlist_order.needs_snapshot(message)
                || self.speed_scroll.blocks(message)
                || self.loop_edits.blocks(message)
                || self.playlist_submission.is_some() && submission::waits_for_playlist(message))
    }

    pub(super) fn defer_intent(&mut self, message: Message) {
        if self.deferred_intents.len() >= MAX_DEFERRED_INTENTS {
            if let Message::AudioEqualizer { revision, .. } = &message {
                self.audio_equalizer_writes.finished(*revision);
            }
            if let Message::Intent(command) = &message
                && let Some((property, revision)) = WindowProperty::for_command(command)
            {
                self.window_writes(property).desktop.finished(revision);
            }
            reject(&message, EngineError::QueueFull);
            crate::record_notice(
                &mut self.playback,
                NoticeSeverity::Error,
                EngineError::QueueFull.to_string(),
            );
            self.mark_changed();
        } else {
            self.deferred_intents.push_back(message);
        }
    }

    pub(super) fn take_ready_intent(&mut self) -> Option<Message> {
        let next = self.deferred_intents.front()?;
        if self.playlist_submission.is_some()
            || self.playlist_order.needs_snapshot(next)
            || self.speed_scroll.blocks(next)
            || self.loop_edits.blocks(next)
        {
            return None;
        }
        let next = self.deferred_intents.pop_front()?;
        self.apply_playlist_order();
        Some(next)
    }
}

pub(super) fn reject(message: &Message, error: EngineError) {
    if let Message::Client(request) = message {
        // The requester may have stopped waiting; the reply then has no recipient.
        let _ = request.pending.reply.send(Err(error));
    }
}
