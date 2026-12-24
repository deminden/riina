use super::Assignments;
use crate::{
    CatalogRow, NativeVideoHost, PlaybackStore, PlayerWindow, diagnostics, file_actions, platform,
    ui_dialogs::{OpenFiles, SelectionMode, dialog_text},
};
use riina_core::{Playback, file_selection, sync::lock};
use riina_ui::FilePurpose;
use std::path::Path;

pub(super) fn open(
    app: &PlayerWindow,
    row: CatalogRow,
    assignments: Assignments,
    playback: PlaybackStore,
    host: Option<slint::Weak<NativeVideoHost>>,
) {
    let Ok(id) = row.token.parse::<i64>() else {
        return;
    };
    let filename = row.path.to_string();
    let epoch = lock(&assignments.0).epoch;
    platform::select_files(
        app,
        host,
        None,
        picker(app, &filename),
        move |app, result| {
            let result = result.and_then(|paths| {
                let Some(paths) = paths else { return Ok(()) };
                let state = lock(&playback).clone();
                assign_selection(&assignments, &state, id, &filename, epoch, paths)
            });
            if let Err(error) = result {
                diagnostics::report(app, error);
            }
        },
    );
}

fn picker(app: &PlayerWindow, filename: &str) -> OpenFiles {
    let directory = file_actions::local_media_path(filename)
        .filter(|path| path != Path::new("-"))
        .and_then(|path| std::path::absolute(path).ok())
        .and_then(|path| path.parent().map(Path::to_owned));
    let (title, filter) = dialog_text(app, FilePurpose::PlaylistSubtitle);
    OpenFiles {
        title,
        filter,
        mode: SelectionMode::PlaylistSubtitles { directory },
    }
}

fn assign_selection(
    assignments: &Assignments,
    state: &Playback,
    id: i64,
    filename: &str,
    epoch: u64,
    paths: Vec<String>,
) -> Result<(), String> {
    // A native dialog may outlive the playlist entry that launched it.
    if !state
        .playlist
        .iter()
        .any(|entry| entry.id == id && entry.filename == filename)
    {
        return Ok(());
    }
    if !paths
        .iter()
        .all(|path| file_selection::is_supported_subtitle(path))
    {
        return Err("Choose supported subtitle files".into());
    }
    assignments.add(filename, epoch, state.generation, paths);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_core::PlaylistEntry;

    #[test]
    fn playlist_picker_accepts_multiple_subtitles_from_the_selected_media_folder() {
        let directory = std::env::temp_dir().join("riina-subtitle-picker");
        let media = directory.join("film.mp4");
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        let picker = picker(&app, media.to_str().unwrap());
        let filter = picker.filter().unwrap();
        assert!(picker.allows_multiple());
        assert_eq!(filter.directory, Some(directory.as_path()));
        assert!(filter.extensions.contains(&"srt"));
        assert!(!filter.extensions.contains(&"mp4"));
    }

    #[test]
    fn picker_validates_the_whole_selection_and_retires_a_replaced_row() {
        let assignments = Assignments::default();
        let filename = "film.mkv";
        let mut state = Playback {
            generation: 20,
            playlist: vec![PlaylistEntry {
                id: 4,
                filename: filename.into(),
                title: None,
                current: false,
                playing: false,
            }]
            .into(),
            ..Playback::default()
        };
        let epoch = lock(&assignments.0).epoch;
        let paths = || vec!["film.en.SRT".into(), "film.fr.ass".into()];
        assign_selection(&assignments, &state, 3, filename, epoch, paths()).unwrap();
        assert!(assignments.manual(filename, 21).is_empty());

        let mut invalid = paths();
        invalid.push("film.mp4".into());
        assert!(assign_selection(&assignments, &state, 4, filename, epoch, invalid).is_err());
        assert!(assignments.manual(filename, 21).is_empty());

        assign_selection(&assignments, &state, 4, filename, epoch, paths()).unwrap();
        assert!(assignments.manual(filename, 20).is_empty());
        assert_eq!(assignments.manual(filename, 21), paths());

        assignments.reset();
        state.generation += 1;
        assign_selection(&assignments, &state, 4, filename, epoch, paths()).unwrap();
        assert!(assignments.manual(filename, 22).is_empty());
    }
}
