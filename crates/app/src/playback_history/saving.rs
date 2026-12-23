//! Write changed history on a background thread, so a slow disk cannot delay playback.
use super::{PlaybackHistoryState, SHARED_PLAYBACK_HISTORIES};
use crate::{background, playback_history_store};
use riina_core::sync::lock;
use std::sync::{Arc, Mutex};

type Archive = Arc<Mutex<PlaybackHistoryState>>;

#[derive(Debug, Default)]
pub(super) struct Progress {
    unsaved: bool,
    writing: bool,
    writer: Option<background::TaskHandle<()>>,
}

impl Progress {
    pub(super) fn request(&mut self) {
        self.unsaved = true;
    }

    /// An edit saved the whole archive itself. A writer that holds an older
    /// copy may still replace that file, so it must write once more.
    pub(super) fn written_directly(&mut self) {
        self.unsaved = self.writing;
    }
}

impl PlaybackHistoryState {
    pub(super) fn save_now(&mut self) {
        if std::mem::take(&mut self.saving.unsaved)
            && let Some(path) = &self.persistence_path
            && let Err(error) = playback_history_store::save(path, &self.entries)
        {
            self.persistence_error = Some(error.into());
        }
    }
}

pub(crate) fn save_in_background(archive: &Archive) {
    let mut state = lock(archive);
    if !state.saving.unsaved || state.saving.writing {
        return;
    }
    let shared = archive.clone();
    match background::spawn_named("riina-history-save", move || write_changes(&shared)) {
        Ok(writer) => {
            state.saving.writing = true;
            state.saving.writer = Some(writer);
        }
        Err(error) => {
            crate::diagnostics::warn!("Could not save playback history in background: {error}");
            state.save_now();
        }
    }
}

fn write_changes(archive: &Archive) {
    loop {
        let (path, entries) = {
            let mut state = lock(archive);
            let unsaved = std::mem::take(&mut state.saving.unsaved);
            let Some(path) = state.persistence_path.clone().filter(|_| unsaved) else {
                state.saving.writing = false;
                return;
            };
            (path, state.entries.clone())
        };
        if let Err(error) = playback_history_store::save(&path, &entries) {
            lock(archive).persistence_error = Some(error.into());
        }
    }
}

/// Complete every pending save before the process exits.
pub(crate) fn finish_saves() {
    let Some(histories) = SHARED_PLAYBACK_HISTORIES.get() else {
        return;
    };
    let archives = lock(histories).values().cloned().collect::<Vec<_>>();
    for archive in archives {
        finish(&archive);
    }
}

fn finish(archive: &Archive) {
    let writer = lock(archive).saving.writer.take();
    if let Some(writer) = writer {
        // A panicking writer has already been reported.
        let _ = writer.join();
    }
    let mut state = lock(archive);
    state.save_now();
    if let Some(error) = state.take_persistence_error() {
        crate::diagnostics::warn!("Could not save playback history: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_core::playback_history::Entry;
    use riina_test_support::TempDir;

    fn archive(directory: &TempDir) -> (Archive, std::path::PathBuf) {
        let path = directory.path().join("playback-history.json");
        let state = PlaybackHistoryState::with_persistence(Vec::new(), Some(path.clone()), None);
        (Arc::new(Mutex::new(state)), path)
    }

    fn record(archive: &Archive, name: String) {
        let mut state = lock(archive);
        state.entries.insert(
            0,
            Entry {
                path: name,
                title: None,
                watch_later_key: None,
                date_ms: 1,
                progress: None,
                duration: 0.0,
            },
        );
        state.save_change();
    }

    #[test]
    fn changes_made_during_a_write_reach_the_disk_before_exit() {
        let directory = TempDir::new("riina-history-background").unwrap();
        let (archive, path) = archive(&directory);
        for index in 0..20 {
            record(&archive, format!("{index}.mkv"));
            save_in_background(&archive);
        }
        finish(&archive);
        let saved = playback_history_store::load(&path).unwrap();
        assert_eq!(saved, lock(&archive).entries());
        assert_eq!(saved.len(), 20);
    }

    #[test]
    fn a_late_write_cannot_restore_cleared_history() {
        let directory = TempDir::new("riina-history-cleared").unwrap();
        let (archive, path) = archive(&directory);
        record(&archive, "private.mkv".into());
        // Hold the state as a writer that has already copied the old entries.
        let old = {
            let mut state = lock(&archive);
            state.saving.unsaved = false;
            state.saving.writing = true;
            state.entries.clone()
        };
        lock(&archive)
            .clear(&directory.path().join("preferences.json"))
            .unwrap();
        playback_history_store::save(&path, &old).unwrap();
        write_changes(&archive);
        assert!(playback_history_store::load(&path).unwrap().is_empty());
        assert!(!lock(&archive).saving.writing);
    }
}
