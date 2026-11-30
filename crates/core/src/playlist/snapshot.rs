use crate::PlaylistEntry;
use std::{ops::Deref, sync::Arc};

/// A native playlist observation shared across updates to the playback clock.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaylistSnapshot(Arc<Rows>);

#[derive(Debug, Default, PartialEq, Eq)]
struct Rows {
    entries: Vec<PlaylistEntry>,
    current: Option<usize>,
    playing: Option<usize>,
}

impl From<Vec<PlaylistEntry>> for PlaylistSnapshot {
    fn from(entries: Vec<PlaylistEntry>) -> Self {
        // The queue cursor can advance before the new file starts playing.
        let (mut current, mut playing) = (None, None);
        for (index, entry) in entries.iter().enumerate() {
            if entry.current {
                current.get_or_insert(index);
            }
            if entry.playing {
                playing.get_or_insert(index);
            }
            if current.is_some() && playing.is_some() {
                break;
            }
        }
        Self(Arc::new(Rows {
            entries,
            current,
            playing,
        }))
    }
}

impl Deref for PlaylistSnapshot {
    type Target = [PlaylistEntry];

    fn deref(&self) -> &Self::Target {
        &self.0.entries
    }
}

impl PlaylistSnapshot {
    pub fn same_snapshot(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub fn current_index(&self) -> Option<usize> {
        self.0.current
    }

    pub fn current(&self) -> Option<&PlaylistEntry> {
        self.0.current.map(|index| &self[index])
    }

    pub fn playing(&self) -> Option<&PlaylistEntry> {
        self.0.playing.map(|index| &self[index])
    }

    pub fn first_current_or_playing(&self) -> Option<&PlaylistEntry> {
        let index = self.0.current.into_iter().chain(self.0.playing).min()?;
        Some(&self[index])
    }

    /// Resolve a file identity even if mpv publishes its flags after START_FILE.
    pub fn index_of(&self, id: i64) -> Option<usize> {
        self.0
            .current
            .into_iter()
            .chain(self.0.playing)
            .find(|&index| self[index].id == id)
            .or_else(|| self.iter().position(|entry| entry.id == id))
    }

    pub fn entry_by_id(&self, id: i64) -> Option<&PlaylistEntry> {
        self.index_of(id).map(|index| &self[index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_observations_index_both_roles_and_keep_old_snapshots() {
        let mut entries = (1..=4_096)
            .map(|id| PlaylistEntry {
                id,
                filename: "duplicate.mkv".to_owned(),
                title: None,
                current: id == 4_096,
                playing: id == 4_095,
            })
            .collect::<Vec<_>>();
        let observed = PlaylistSnapshot::from(entries.clone());
        assert!(observed.same_snapshot(&observed.clone()));
        assert_eq!(observed.current_index(), Some(4_095));
        assert_eq!(observed.current().map(|entry| entry.id), Some(4_096));
        assert_eq!(observed.playing().map(|entry| entry.id), Some(4_095));
        assert_eq!(
            observed.first_current_or_playing().map(|entry| entry.id),
            Some(4_095)
        );
        assert_eq!(observed.index_of(4_096), Some(4_095));
        assert_eq!(observed.index_of(3), Some(2));
        assert_eq!(observed.index_of(0), None);

        entries.rotate_right(1);
        entries.last_mut().unwrap().playing = false;
        let replacement = PlaylistSnapshot::from(entries);
        assert!(!observed.same_snapshot(&replacement));
        assert_eq!(replacement.current_index(), Some(0));
        assert!(replacement.playing().is_none());
        assert!(observed.playing().is_some());
    }
}
