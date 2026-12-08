//! Read both native repeat properties before advancing a menu or playlist action.
use super::{
    Command, EngineError, EventRef, Handle, Message, Operation, Pending, ReplyKind, WorkerState,
};
use crate::{ffi::event_id, worker::writes_property};
use riina_core::{NoticeSeverity, Playback, key_bindings::parse_mpv_input};
use std::{collections::BTreeSet, time::Instant};

#[derive(Default)]
pub(super) struct Edits {
    read: Option<(u64, Command)>,
    writes: BTreeSet<u64>,
}

pub(super) struct ReadResult {
    command: Command,
    client: Option<Pending>,
    options: Result<(String, String), String>,
}

pub(super) fn reads_mode(command: &Command) -> bool {
    matches!(command, Command::CycleLoop | Command::ToggleLoopMode(_))
}

pub(super) fn is_loop_property(name: &str) -> bool {
    let name = name
        .strip_prefix("options/")
        .or_else(|| name.strip_prefix("file-local-options/"))
        .unwrap_or(name);
    matches!(name, "loop-file" | "loop-playlist" | "loop")
}

pub(super) fn writes_loop(args: &[String]) -> bool {
    args.get(1)
        .is_some_and(|property| is_loop_property(property) && writes_property(args, property))
}

fn edits_loop(command: &Command) -> bool {
    reads_mode(command)
        || matches!(command, Command::ToggleFileLoop | Command::SetLoopMode(_))
        || matches!(command, Command::MpvInputAction(action)
        if parse_mpv_input(action).is_ok_and(|commands| {
            commands.iter().any(|command| writes_loop(command.arguments()))
        }))
}

impl Edits {
    pub(super) fn blocks(&self, message: &Message) -> bool {
        if self.read.is_some() {
            return true;
        }
        if self.writes.is_empty() {
            return false;
        }
        match message {
            Message::Intent(command) | Message::MediaIntent { command, .. } => edits_loop(command),
            Message::Client(request) => match &request.operation {
                Operation::Intent(command) => edits_loop(command),
                Operation::Read { name, .. } | Operation::Write { name, .. } => {
                    name.to_str().is_ok_and(is_loop_property)
                }
                Operation::RegisterHook(_) => false,
            },
            _ => false,
        }
    }

    pub(super) fn submitted(&mut self, id: u64) {
        self.writes.insert(id);
    }

    pub(super) fn replied(&mut self, id: u64) {
        self.writes.remove(&id);
    }

    fn take_read(&mut self, event: &EventRef<'_>) -> Option<Command> {
        if event.id() != event_id::COMMAND_REPLY {
            return None;
        }
        self.read
            .take_if(|(id, _)| *id == event.userdata())
            .map(|(_, command)| command)
    }
}

impl WorkerState {
    pub(super) fn read_loop_mode(
        &mut self,
        handle: &Handle,
        command: Command,
    ) -> Result<u64, EngineError> {
        self.next_id += 1;
        // One native command samples both options together, after preceding writes.
        let args = [
            c"raw".to_owned(),
            c"expand-text".to_owned(),
            c"${=loop-file}\n${=loop-playlist}".to_owned(),
        ];
        handle.command(self.next_id, &args)?;
        self.loop_edits.read = Some((self.next_id, command));
        Ok(self.next_id)
    }

    pub(super) fn take_loop_mode_read(&mut self, event: &EventRef<'_>) -> Option<ReadResult> {
        let command = self.loop_edits.take_read(event)?;
        let client = self.client_requests.remove(&event.userdata());
        let options = match event.error() {
            Some(error) => Err(error),
            None => event
                .command_result()
                .as_ref()
                .and_then(serde_json::Value::as_str)
                .and_then(|text| text.split_once('\n'))
                .filter(|(file, playlist)| !file.is_empty() && !playlist.is_empty())
                .map(|(file, playlist)| (file.to_owned(), playlist.to_owned()))
                .ok_or_else(|| "The native repeat settings are unavailable".into()),
        };
        Some(ReadResult {
            command,
            client,
            options,
        })
    }

    pub(super) fn finish_loop_mode_read(&mut self, handle: &Handle, result: ReadResult) {
        let ReadResult {
            command,
            client,
            options,
        } = result;
        let applied = options.and_then(|(file, playlist)| {
            let state = Playback {
                loop_file: Some(file),
                loop_playlist: Some(playlist),
                ..Playback::default()
            };
            let plan = command.plan(&state).map_err(|error| error.to_string())?;
            for args in plan.commands {
                self.issue(handle, &args, ReplyKind::Plain)?;
            }
            Ok(())
        });
        match applied {
            Ok(()) => {
                if let Some(client) = client {
                    self.client_requests.insert(self.next_id, client);
                }
            }
            Err(message) => {
                if let Some(client) = client {
                    if client.deadline > Instant::now() {
                        // The requester may have stopped waiting; the reply then has no recipient.
                        let _ = client.reply.send(Err(EngineError::Native {
                            call: "repeat settings",
                            message,
                        }));
                    }
                } else {
                    crate::record_notice(&mut self.playback, NoticeSeverity::Error, message);
                    self.mark_changed();
                }
            }
        }
    }
}
