//! Place an authoritative playlist read between dependent native edits.
use super::{EventRef, Handle, WorkerState};
use crate::{EngineError, Message, MpvPropertyFormat, client_request::Operation, ffi::event_id};
use riina_core::{Command, NoticeSeverity, PlaylistEntry, key_bindings::mpv_action_commands};
use std::{
    collections::{BTreeSet, VecDeque},
    sync::Arc,
};

const MAX_WAITING_EDITS: usize = 64;

#[derive(Default)]
pub(super) struct Order {
    pending: BTreeSet<u64>,
    waiting: VecDeque<Message>,
    read: Option<u64>,
    snapshot: Option<Arc<Vec<PlaylistEntry>>>,
    dirty: bool,
}

impl Order {
    pub(super) fn should_defer(&self, message: &Message) -> bool {
        !matches!(message, Message::Wake)
            && (!self.waiting.is_empty() || (self.dirty && depends_on_order(message)))
    }

    pub(super) fn defer(&mut self, message: Message) -> bool {
        if self.waiting.len() == MAX_WAITING_EDITS {
            reject(message, EngineError::QueueFull);
            false
        } else {
            self.waiting.push_back(message);
            true
        }
    }

    pub(super) fn submitted(&mut self, id: u64, args: &[String]) {
        if changes_playlist(args) {
            self.property_submitted(id);
        }
    }

    pub(super) fn property_submitted(&mut self, id: u64) {
        self.pending.insert(id);
        self.dirty = true;
        self.read = None;
        self.snapshot = None;
    }

    pub(super) fn replied(&mut self, id: u64) {
        self.pending.remove(&id);
    }

    pub(super) fn recover(&mut self) {
        self.pending.clear();
        self.read = None;
        self.snapshot = None;
        self.dirty = true;
    }

    fn waiting_for_order(&self) -> bool {
        self.dirty && self.waiting.front().is_some_and(depends_on_order)
    }

    fn reject_waiting_edits(&mut self) {
        for message in std::mem::take(&mut self.waiting) {
            if depends_on_order(&message) {
                reject(
                    message,
                    EngineError::InvalidArgument {
                        reason: "The native playlist order could not be confirmed",
                    },
                );
            } else {
                self.waiting.push_back(message);
            }
        }
    }
}

impl WorkerState {
    pub(super) fn take_ready_playlist_edit(&mut self) -> Option<Message> {
        if self.playlist_submission.is_some() {
            return None;
        }
        let order = &mut self.playlist_order;
        if order.waiting_for_order() {
            return None;
        }
        let message = order.waiting.pop_front()?;
        if let Some(snapshot) = order.snapshot.take()
            && self.playback.playlist != snapshot
        {
            self.playback.playlist = snapshot;
            self.mark_changed();
        }
        Some(message)
    }

    pub(super) fn request_playlist_order(&mut self, handle: &Handle) {
        if self.playlist_submission.is_some() {
            return;
        }
        let order = &mut self.playlist_order;
        if !order.waiting_for_order() || !order.pending.is_empty() || order.read.is_some() {
            return;
        }
        self.next_id += 1;
        let operation = Operation::Read {
            name: c"playlist".into(),
            format: MpvPropertyFormat::Node,
        };
        match handle.request_property(self.next_id, &operation) {
            Ok(()) => order.read = Some(self.next_id),
            Err(error) => self.reject_playlist_read(error.to_string()),
        }
    }

    pub(super) fn take_playlist_order_reply(&mut self, event: &EventRef<'_>) -> bool {
        let order = &mut self.playlist_order;
        if event.id() != event_id::GET_PROPERTY_REPLY || order.read != Some(event.userdata()) {
            return false;
        }
        order.read = None;
        let snapshot = event
            .client_reply()
            .map_err(|error| error.to_string())
            .and_then(|value| {
                serde_json::from_value::<Vec<PlaylistEntry>>(value)
                    .map_err(|error| error.to_string())
            });
        match snapshot {
            Ok(entries) => {
                order.snapshot = Some(entries.into());
                order.dirty = false;
            }
            Err(error) => self.reject_playlist_read(error),
        }
        true
    }

    fn reject_playlist_read(&mut self, error: String) {
        self.playlist_order.reject_waiting_edits();
        self.report_playlist_order_error(format!("Could not confirm playlist order: {error}"));
    }

    pub(super) fn report_playlist_order_error(&mut self, message: String) {
        crate::record_notice(&mut self.playback, NoticeSeverity::Error, message);
        self.mark_changed();
    }
}

fn depends_on_order(message: &Message) -> bool {
    let command = match message {
        Message::Intent(command)
        | Message::PlaylistEdit(command)
        | Message::MediaIntent { command, .. }
        | Message::OpenStream(command, ..) => command,
        Message::Client(request) => match &request.operation {
            Operation::Intent(command) => command,
            Operation::Write { name, .. } => return changes_position(name.to_bytes()),
            _ => return false,
        },
        _ => return false,
    };
    match command {
        Command::PluginMpv(command) => command.name().starts_with("playlist-"),
        Command::MpvInputAction(action) => mpv_action_commands(action)
            .is_ok_and(|commands| commands.iter().any(|args| changes_playlist(args))),
        Command::OpenMediaLink(link) => link.append,
        _ => matches!(
            command,
            Command::PlaylistNext
                | Command::PlaylistPrevious
                | Command::TogglePlaylistShuffle
                | Command::SetPlaylistShuffle(_)
                | Command::SortPlaylist(_)
                | Command::ClearPlaylist
                | Command::SelectPlaylistEntry(_)
                | Command::SelectPlaylistId(_)
                | Command::RemovePlaylistId(_)
                | Command::RemovePlaylistIds(_)
                | Command::RemoveDeletedPlaylistEntries(_)
                | Command::QueuePlaylistIdsNext(_)
                | Command::RemovePlaylistEntry(_)
                | Command::MovePlaylistId { .. }
                | Command::MovePlaylistIdsBefore { .. }
                | Command::MovePlaylistIdBefore { .. }
                | Command::MovePlaylistEntry { .. }
                | Command::AppendFiles(_)
                | Command::InsertPlaylistTrack { .. }
                | Command::InsertPlaylistFiles { .. }
                | Command::InsertPlaylistFilesBefore { .. }
                | Command::InsertPlaylistFilesAroundCurrent { .. }
        ),
    }
}

pub(super) fn changes_playlist(args: &[String]) -> bool {
    match args.first().map(String::as_str) {
        Some("loadfile" | "loadlist" | "stop") => true,
        Some("set" | "add" | "cycle" | "cycle-values" | "multiply") => args
            .get(1)
            .is_some_and(|property| changes_position(property.as_bytes())),
        Some(name) => name.starts_with("playlist-"),
        None => false,
    }
}

pub(super) fn changes_position(name: &[u8]) -> bool {
    matches!(name, b"playlist-pos" | b"playlist-pos-1")
}

fn reject(message: Message, error: EngineError) {
    if let Message::Client(request) = message {
        let _ = request.pending.reply.send(Err(error));
    }
}
