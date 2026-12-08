//! Dispatch client requests and connect asynchronous results to their callers.
use super::{
    EngineError, Handle, Operation, Request, WindowProperty, WorkerState, loop_mode,
    matched_subtitle, playlist_order, speed_scroll,
};
use std::time::Instant;

enum ClientSubmission {
    Complete,
    NativeReply(u64),
    Playlist,
}

impl WorkerState {
    pub(super) fn request_client(&mut self, handle: &Handle, mut request: Request) {
        const MAX_PENDING_REQUESTS: usize = 32;
        if let Operation::Read { name, .. } = &mut request.operation
            && name
                .to_str()
                .is_ok_and(|name| self.stream_auth.protects(name))
        {
            *name = c"path".to_owned();
        }
        let now = Instant::now();
        self.client_requests
            .retain(|_, pending| pending.deadline > now);
        let sent = if request.pending.deadline <= now {
            Err(EngineError::ClientTimeout)
        } else if self.client_requests.len() >= MAX_PENDING_REQUESTS {
            Err(EngineError::QueueFull)
        } else {
            request
                .apply_volume_limit(self.volume_limit())
                .and_then(|()| self.submit_client(handle, request.operation))
        };
        match sent {
            Ok(ClientSubmission::NativeReply(id)) => {
                self.client_requests.insert(id, request.pending);
            }
            Ok(ClientSubmission::Playlist) => {
                if let Some(plan) = &mut self.playlist_submission {
                    plan.client = Some(request.pending);
                }
            }
            result => {
                // The requester may have stopped waiting; the reply then has no recipient.
                let _ = request
                    .pending
                    .reply
                    .send(result.map(|_| serde_json::Value::Null));
            }
        }
    }

    fn submit_client(
        &mut self,
        handle: &Handle,
        operation: Operation,
    ) -> Result<ClientSubmission, EngineError> {
        if let Operation::RegisterHook(registration) = operation {
            self.hooks.register(handle, registration)?;
            return Ok(ClientSubmission::Complete);
        }
        if let Operation::Intent(command) = operation {
            if let Some(result) = self.read_before_intent(handle, &command) {
                return result.map(ClientSubmission::NativeReply);
            }
            let before = self.next_id;
            let was_idle = self.playlist_submission.is_none();
            self.handle_intent(handle, command);
            if was_idle && self.playlist_submission.is_some() {
                return Ok(ClientSubmission::Playlist);
            }
            // The final submitted step of a typed intent acknowledges the command.
            // Every step still goes through the regular command-reply handling.
            return Ok(
                if self.next_id != before && self.pending.contains_key(&self.next_id) {
                    ClientSubmission::NativeReply(self.next_id)
                } else {
                    ClientSubmission::Complete
                },
            );
        }
        self.next_id += 1;
        handle.request_property(self.next_id, &operation)?;
        if let Operation::Write { name, .. } = &operation {
            if let Some(property) = name.to_str().ok().and_then(WindowProperty::for_name) {
                self.submit_client_window_write(property);
            }
            if name.to_str().is_ok_and(loop_mode::is_loop_property) {
                self.loop_edits.submitted(self.next_id);
            }
            if name
                .to_str()
                .is_ok_and(matched_subtitle::selection_property)
            {
                self.matched_subtitle = None;
            }
            match name.to_bytes() {
                b"pause" => self.load_resume.cancel(),
                name if speed_scroll::is_speed_property(name) => {
                    self.speed_scroll.submitted(self.next_id);
                }
                property if playlist_order::changes_position(property) => {
                    self.playlist_order.property_submitted(self.next_id);
                }
                _ => {}
            }
        }
        Ok(ClientSubmission::NativeReply(self.next_id))
    }
}
