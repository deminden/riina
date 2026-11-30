use super::{Command, WorkerState};
use crate::ffi::{EndFile, end_reason};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct PlaylistShuffle {
    pending: BTreeMap<u64, Change>,
    initial_playlist: Option<InitialPlaylist>,
}

enum InitialPlaylist {
    Submitted(u64),
    Starting,
    Loading(i64),
    Expanded,
}

enum Change {
    Fifo(bool),
    LoadList,
}

impl PlaylistShuffle {
    pub(super) fn submitted(&mut self, id: u64, args: &[String]) {
        if super::playlist_order::changes_playlist(args) {
            self.initial_playlist = None;
        }
        let change = match args.first().map(String::as_str) {
            Some("playlist-shuffle") => Change::Fifo(true),
            Some(
                "playlist-unshuffle" | "loadfile" | "playlist-clear" | "playlist-remove"
                | "playlist-move",
            ) => Change::Fifo(false),
            Some("stop") if args.get(1).is_none_or(|flag| flag != "keep-playlist") => {
                Change::Fifo(false)
            }
            Some("loadlist") => Change::LoadList,
            _ => return,
        };
        self.pending.insert(id, change);
    }

    pub(super) fn expected(&self, confirmed: bool) -> bool {
        self.pending
            .values()
            .rev()
            .find_map(|change| match change {
                Change::Fifo(enabled) => Some(*enabled),
                // libmpv reads a playlist off the command thread before applying it.
                Change::LoadList => None,
            })
            .unwrap_or(confirmed)
    }

    pub(super) fn replied(&mut self, id: u64, failed: bool) -> Option<bool> {
        if matches!(self.initial_playlist, Some(InitialPlaylist::Submitted(command)) if command == id)
        {
            self.initial_playlist = (!failed).then_some(InitialPlaylist::Starting);
        }
        let change = self.pending.remove(&id)?;
        (!failed).then_some(matches!(change, Change::Fifo(true)))
    }

    pub(super) fn watch_initial_playlist(&mut self, play_command: u64) {
        self.initial_playlist = Some(InitialPlaylist::Submitted(play_command));
    }

    pub(super) fn file_started(&mut self, entry: Option<i64>) {
        match self.initial_playlist {
            Some(InitialPlaylist::Starting) => {
                self.initial_playlist = entry.map(InitialPlaylist::Loading);
            }
            Some(InitialPlaylist::Loading(_) | InitialPlaylist::Expanded) => {
                self.initial_playlist = None;
            }
            _ => {}
        }
    }

    pub(super) fn file_loaded(&mut self) {
        if matches!(self.initial_playlist, Some(InitialPlaylist::Loading(_))) {
            self.initial_playlist = None;
        }
    }

    pub(super) fn file_ended(&mut self, end: &EndFile) -> bool {
        if matches!(self.initial_playlist, Some(InitialPlaylist::Loading(id)) if id == end.playlist_entry_id)
        {
            self.initial_playlist = (end.reason == end_reason::REDIRECT
                && end.playlist_insert_num_entries > 0)
                .then_some(InitialPlaylist::Expanded);
            return self.initial_playlist.is_some();
        }
        false
    }

    pub(super) fn take_expanded_initial_playlist(&mut self) -> bool {
        self.initial_playlist
            .take_if(|stage| matches!(stage, InitialPlaylist::Expanded))
            .is_some()
    }
}

impl WorkerState {
    pub(super) fn track_shuffled_open_step(&mut self, command: &Command, action: &[String]) {
        if let Command::OpenShuffledPlaylist(paths) = command {
            match action.first().map(String::as_str) {
                Some("playlist-shuffle") => {
                    self.playback.explicit_playlist = true;
                    self.mark_changed();
                }
                Some("playlist-play-index") if paths.len() == 1 && self.playlist_end.installed => {
                    self.playlist_shuffle.watch_initial_playlist(self.next_id);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_edits_preserve_shuffle_and_async_loads_reset_it_when_applied() {
        let mut shuffle = PlaylistShuffle::default();
        shuffle.submitted(1, &["playlist-shuffle".into()]);
        assert!(shuffle.expected(false));

        shuffle.submitted(2, &["playlist-remove".into(), "99".into()]);
        assert!(!shuffle.expected(false));
        assert_eq!(shuffle.replied(1, false), Some(true));
        assert_eq!(shuffle.replied(2, true), None);
        assert!(shuffle.expected(true));

        shuffle.submitted(3, &["loadlist".into(), "list.m3u".into()]);
        assert!(shuffle.expected(true));
        shuffle.submitted(4, &["playlist-shuffle".into()]);
        assert_eq!(shuffle.replied(4, false), Some(true));
        assert!(shuffle.expected(true));
        assert_eq!(shuffle.replied(3, false), Some(false));
    }

    #[test]
    fn only_the_initial_loaded_entry_can_trigger_a_redirect_shuffle() {
        let mut shuffle = PlaylistShuffle::default();
        let redirect = EndFile {
            reason: end_reason::REDIRECT,
            error: 0,
            playlist_entry_id: 51,
            playlist_insert_id: 52,
            playlist_insert_num_entries: 4,
        };
        shuffle.watch_initial_playlist(10);
        assert!(!shuffle.take_expanded_initial_playlist());
        shuffle.replied(10, false);
        shuffle.file_started(Some(50));
        assert!(!shuffle.file_ended(&redirect));
        shuffle.file_started(Some(51));
        assert!(!shuffle.file_ended(&redirect));

        shuffle.watch_initial_playlist(11);
        shuffle.replied(11, false);
        shuffle.file_started(Some(51));
        assert!(shuffle.file_ended(&redirect));
        assert!(shuffle.take_expanded_initial_playlist());
        assert!(!shuffle.take_expanded_initial_playlist());

        shuffle.watch_initial_playlist(12);
        shuffle.replied(12, false);
        shuffle.file_started(Some(51));
        shuffle.submitted(
            13,
            &[
                "loadfile".into(),
                "replacement.mkv".into(),
                "replace".into(),
            ],
        );
        assert!(!shuffle.file_ended(&redirect));
        assert!(!shuffle.take_expanded_initial_playlist());
    }
}
