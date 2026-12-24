//! Save the observed playlist as an M3U8 file from the File menu.

use crate::{NativeVideoHost, PlayerWindow, background, platform, ui_dialogs::SaveFile};
use riina_core::PlaylistEntry;
use slint::ComponentHandle;
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) fn install(
    app: &PlayerWindow,
    host: Option<slint::Weak<NativeVideoHost>>,
    playback: &crate::PlaybackStore,
) {
    let weak = app.as_weak();
    let playback = playback.clone();
    let pending = Arc::new(AtomicBool::new(false));
    app.menu_actions().on_save_current_playlist(move || {
        if let Some(app) = weak.upgrade() {
            save_current_playlist(&app, host.clone(), &playback, &pending);
        }
    });
}

fn save_current_playlist(
    app: &PlayerWindow,
    host: Option<slint::Weak<NativeVideoHost>>,
    playback: &crate::PlaybackStore,
    pending: &Arc<AtomicBool>,
) {
    let Some(reservation) = ExportReservation::take(pending) else {
        return;
    };
    match playback.lock() {
        Ok(state) if !state.playlist.is_empty() => {}
        Ok(_) => return crate::diagnostics::tell(app, riina_ui::PlayerNotice::NoPlaylist),
        Err(_) => return crate::diagnostics::notice(app, "Could not read the current playlist"),
    }
    let playback = playback.clone();
    let (title, filter) = crate::ui_dialogs::dialog_text(app, riina_ui::FilePurpose::SavePlaylist);
    let file = SaveFile {
        title,
        name: "playlist.m3u8".into(),
        filter,
        extension: "m3u8".into(),
        alternate_extensions: &[],
    };
    platform::save_file_dialog(app, host, file, move |app, destination| {
        let path = match destination {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(error) => return report(app, Err(error)),
        };
        // The playlist may have changed while the user chose a destination.
        let entries = match playback.lock() {
            Ok(state) => state.playlist.clone(),
            Err(_) => return report(app, Err("Could not read the current playlist")),
        };
        let weak = app.as_weak();
        if let Err(error) = background::spawn_named("playlist-export", move || {
            let result = export(&path, &entries);
            // Fails only after the event loop has closed, when the update has no recipient.
            let _ = background::to_ui(weak, move |app| {
                report(&app, result);
                drop(reservation);
            });
        }) {
            report(app, Err(error));
        }
    });
}

struct ExportReservation(Arc<AtomicBool>);

impl ExportReservation {
    fn take(pending: &Arc<AtomicBool>) -> Option<Self> {
        if pending.swap(true, Ordering::AcqRel) {
            return None;
        }
        Some(Self(pending.clone()))
    }
}

impl Drop for ExportReservation {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn export(path: &Path, entries: &[PlaylistEntry]) -> std::io::Result<()> {
    let content = riina_core::playlist::format_m3u8(entries)?;
    platform::settings_file::save(path, &content)
}

fn report(app: &PlayerWindow, result: Result<(), impl std::fmt::Display>) {
    match result {
        Ok(()) => crate::diagnostics::tell(app, riina_ui::PlayerNotice::PlaylistSaved),
        Err(error) => crate::diagnostics::report(app, format!("Could not save playlist: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_test_support::TempDir;

    fn entry(id: i64, filename: &str) -> PlaylistEntry {
        PlaylistEntry {
            id,
            filename: filename.into(),
            title: None,
            current: false,
            playing: false,
        }
    }

    #[test]
    fn export_replaces_a_file_with_ordered_utf8_and_keeps_it_on_invalid_input() {
        let directory = TempDir::new("playlist-export").unwrap();
        let path = directory.path().join("Séance.m3u8");
        std::fs::write(&path, "old playlist").unwrap();
        let local = directory.path().join("Café A.mkv");
        let local = local.to_str().unwrap();
        let entries = [
            entry(1, local),
            entry(2, "https://example.test/live"),
            entry(3, local),
        ];
        export(&path, &entries).unwrap();
        let expected = format!("{local}\nhttps://example.test/live\n{local}\n");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);

        let invalid = entry(4, "invalid\nentry");
        assert!(export(&path, &[entries[0].clone(), invalid]).is_err());
        assert!(export(&path, &[]).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
    }

    #[test]
    fn an_in_flight_export_blocks_only_its_own_players_next_save() {
        let first = Arc::new(AtomicBool::new(false));
        let second = Arc::new(AtomicBool::new(false));
        let exporting = ExportReservation::take(&first).unwrap();
        assert!(ExportReservation::take(&first).is_none());
        assert!(ExportReservation::take(&second).is_some());
        drop(exporting);
        assert!(ExportReservation::take(&first).is_some());
    }
}
