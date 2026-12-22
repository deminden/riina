//! Place an authoritative playlist read between dependent native edits.
use super::{EventRef, Handle, WorkerState, intent_queue};
use crate::{EngineError, Message, MpvPropertyFormat, client_request::Operation, ffi::event_id};
use riina_core::{
    Command, NoticeSeverity, key_bindings::mpv_action_commands, playlist::PlaylistSnapshot,
};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Order {
    pending: BTreeSet<u64>,
    read: Option<u64>,
    snapshot: Option<PlaylistSnapshot>,
    dirty: bool,
    /// A direct read replaced the observed order. libmpv stays silent if a
    /// later edit restores the last order it reported.
    unobserved: bool,
}

impl Order {
    pub(super) fn needs_snapshot(&self, message: &Message) -> bool {
        self.dirty && depends_on_order(message)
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

    pub(super) fn observed(&mut self) {
        self.unobserved = false;
    }

    pub(super) fn recover(&mut self) {
        self.pending.clear();
        self.read = None;
        self.snapshot = None;
        self.dirty = true;
    }
}

impl WorkerState {
    pub(super) fn apply_playlist_order(&mut self) {
        if let Some(snapshot) = self.playlist_order.snapshot.take()
            && self.playback.playlist != snapshot
        {
            self.playback.playlist = snapshot;
            self.playlist_order.unobserved = true;
            self.mark_changed();
        }
    }

    pub(super) fn request_playlist_order(&mut self, handle: &Handle) {
        if self.playlist_submission.is_some() {
            return;
        }
        if self.deferred_intents.is_empty() {
            self.apply_playlist_order();
        }
        let order = &mut self.playlist_order;
        let needed = order.dirty && order.unobserved
            || self
                .deferred_intents
                .front()
                .is_some_and(|next| order.needs_snapshot(next));
        if !needed || !order.pending.is_empty() || order.read.is_some() {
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
        match event.playlist_reply() {
            Ok(snapshot) => {
                order.snapshot = Some(snapshot);
                order.dirty = false;
            }
            Err(error) => self.reject_playlist_read(error),
        }
        true
    }

    fn reject_playlist_read(&mut self, error: String) {
        self.playlist_order.unobserved = false;
        self.deferred_intents.retain(|message| {
            if !depends_on_order(message) {
                return true;
            }
            intent_queue::reject(
                message,
                EngineError::InvalidArgument {
                    reason: "The native playlist order could not be confirmed",
                },
            );
            false
        });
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
                | Command::StepPlaylistPreservingPause(_)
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
