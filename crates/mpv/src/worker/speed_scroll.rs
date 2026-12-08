//! A wheel step reads the native rate after preceding writes and commits its own rate before the next step.
use super::{EventRef, Handle, Message, Pending, ReplyKind, WorkerState, writes_property};
use crate::{EngineError, MpvPropertyFormat, client_request::Operation, ffi::event_id};
use riina_core::{Command, NoticeSeverity};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Scroll {
    writes: BTreeSet<u64>,
    read: Option<(u64, f64)>,
    scroll_write: Option<u64>,
}

pub(super) fn is_speed_property(name: &[u8]) -> bool {
    matches!(
        name,
        b"speed" | b"options/speed" | b"file-local-options/speed"
    )
}

pub(super) fn writes_speed(args: &[String]) -> bool {
    args.get(1).is_some_and(|property| {
        is_speed_property(property.as_bytes()) && writes_property(args, property)
    })
}

impl Scroll {
    pub(super) fn blocks(&self, message: &Message) -> bool {
        if self.read.is_some() || self.scroll_write.is_some() {
            return true;
        }
        if self.writes.is_empty() {
            return false;
        }
        let command = match message {
            Message::Intent(command) | Message::MediaIntent { command, .. } => command,
            Message::Client(request) => match &request.operation {
                Operation::Intent(command) => command,
                _ => return false,
            },
            _ => return false,
        };
        matches!(command, Command::ScrollSpeed(_))
    }

    pub(super) fn submitted(&mut self, id: u64) {
        self.writes.insert(id);
    }

    pub(super) fn replied(&mut self, id: u64) {
        self.writes.remove(&id);
        if self.scroll_write == Some(id) {
            self.scroll_write = None;
        }
    }

    pub(super) fn take_read(
        &mut self,
        event: &EventRef<'_>,
    ) -> Option<(f64, Result<Value, EngineError>)> {
        let (id, fraction) = self.read?;
        if event.id() != event_id::GET_PROPERTY_REPLY || event.userdata() != id {
            return None;
        }
        self.read = None;
        Some((fraction, event.client_reply()))
    }
}

impl WorkerState {
    pub(super) fn read_scroll_speed(
        &mut self,
        handle: &Handle,
        fraction: f64,
    ) -> Result<u64, EngineError> {
        if !fraction.is_finite() {
            return Err(EngineError::InvalidArgument {
                reason: "The playback speed scroll amount is invalid",
            });
        }
        self.next_id += 1;
        let read = Operation::Read {
            name: c"speed".to_owned(),
            format: MpvPropertyFormat::Number,
        };
        handle.request_property(self.next_id, &read)?;
        self.speed_scroll.read = Some((self.next_id, fraction));
        Ok(self.next_id)
    }

    pub(super) fn finish_scroll_speed(
        &mut self,
        handle: &Handle,
        fraction: f64,
        result: Result<Value, EngineError>,
        client: Option<Pending>,
    ) {
        let result = result.and_then(|value| {
            let rate = value
                .as_f64()
                .filter(|rate| rate.is_finite() && *rate > 0.0)
                .ok_or(EngineError::InvalidArgument {
                    reason: "The current playback speed is unavailable",
                })?;
            let mut target = next_rate(rate, fraction);
            if client.is_none() {
                // Round every step, including those that arrived during the read.
                // An intervening non-scroll command still observes the earlier write.
                while let Some(Message::Intent(Command::ScrollSpeed(fraction))) =
                    self.deferred_intents.front()
                    && fraction.is_finite()
                {
                    target = next_rate(target, *fraction);
                    self.deferred_intents.pop_front();
                }
            }
            let args = ["set".into(), "speed".into(), target.to_string()];
            self.issue(handle, &args, ReplyKind::SpeedWrite { from_arrow: false })
                .map_err(|message| EngineError::Native {
                    call: "set speed",
                    message,
                })
        });
        match result {
            Ok(()) => {
                self.speed_scroll.scroll_write = Some(self.next_id);
                if let Some(client) = client {
                    self.client_requests.insert(self.next_id, client);
                }
            }
            Err(error) => {
                if let Some(client) = client {
                    // The requester may have stopped waiting; the reply then has no recipient.
                    let _ = client.reply.send(Err(error));
                } else {
                    crate::record_notice(
                        &mut self.playback,
                        NoticeSeverity::Error,
                        error.to_string(),
                    );
                    self.mark_changed();
                }
            }
        }
    }
}

fn next_rate(rate: f64, fraction: f64) -> f64 {
    let target = (rate + rate * fraction).clamp(0.05, 4.0);
    (target * 1000.0).round() / 1000.0
}
