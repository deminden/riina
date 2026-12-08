//! Dialog intent is shared; each backend owns native presentation and modality.
use crate::{
    NativeVideoHost, PlayerWindow, WelcomeWindow, media_open, player::surface::PlayerDisplay,
};
use slint::{
    ComponentHandle,
    winit_030::{WinitWindowAccessor, winit::window::Window},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

mod tracks;
pub(crate) use tracks::TrackFile;
use tracks::TrackRequest;

// AppKit can choose files and folders in one media panel.
pub(crate) const SEPARATE_FOLDER_PICKER: bool =
    cfg!(any(target_os = "windows", target_os = "linux"));

pub(crate) struct SaveFile {
    pub(crate) title: &'static str,
    pub(crate) name: String,
    pub(crate) filter: &'static str,
    pub(crate) extension: String,
    pub(crate) alternate_extensions: &'static [&'static str],
}

impl SaveFile {
    pub(crate) fn extensions(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.extension.as_str()).chain(self.alternate_extensions.iter().copied())
    }
}

pub(crate) fn open(
    app: &PlayerWindow,
    host: Option<slint::Weak<NativeVideoHost>>,
    purpose: Purpose,
    sender: riina_mpv::CommandSender,
    welcome: Option<slint::Weak<WelcomeWindow>>,
) {
    let picker = purpose.picker();
    let display = welcome.as_ref().map(|welcome| PlayerDisplay {
        welcome: Some(welcome.clone()),
        host: host.clone(),
    });
    crate::platform::select_files(app, host, welcome, picker, move |app, result| {
        if !app.get_player_manager_ready() {
            return;
        }
        let media = matches!(purpose, Purpose::Media(_));
        let result = match result {
            Ok(Some(paths)) => dispatch_selection(app, purpose, paths, sender, display),
            Ok(None) => return,
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            if media {
                app.invoke_file_selection_failed(
                    riina_ui::FileSelectionError::Failed,
                    error.into(),
                );
            } else {
                app.set_status(error.into());
            }
        }
    });
}

/// Reserve the player's single file-dialog slot and note the user's activity.
/// Returns false when a picker is already open, so queued shortcuts do nothing.
pub(crate) fn reserve_dialog(app: &PlayerWindow) -> bool {
    let dialog = app.global::<riina_ui::PlayerDialogState>();
    if dialog.get_dialog_open() {
        return false;
    }
    dialog.set_dialog_open(true);
    app.global::<riina_ui::PlayerControlActions>()
        .invoke_activity();
    true
}

/// Release a reservation whose picker task could not be scheduled.
pub(crate) fn abandon_dialog(app: &slint::Weak<PlayerWindow>, error: &impl std::fmt::Display) {
    if let Some(app) = app.upgrade() {
        app.global::<riina_ui::PlayerDialogState>()
            .set_dialog_open(false);
        app.set_status(error.to_string().into());
    }
}

pub(crate) async fn picker_window(
    app: &PlayerWindow,
    welcome: Option<&slint::Weak<WelcomeWindow>>,
) -> Result<Arc<Window>, String> {
    let result = if let Some(welcome) = welcome {
        welcome
            .upgrade()
            .ok_or("The Welcome window was closed")?
            .window()
            .winit_window()
            .await
    } else {
        app.window().winit_window().await
    };
    result.map_err(|error| error.to_string())
}

pub(crate) enum Purpose {
    Media(MediaPicker),
    Playlist,
    PlaylistFolders,
    ExternalTrack(TrackRequest),
}

pub(crate) enum MediaPicker {
    Files,
    FilesAlternative,
    Folders,
}

impl Purpose {
    pub(crate) fn picker(&self) -> OpenFiles {
        match self {
            Self::Media(MediaPicker::Files | MediaPicker::FilesAlternative) => {
                OpenFiles::media("Open File")
            }
            Self::Media(MediaPicker::Folders) => OpenFiles::folders("Open Folder", true),
            Self::Playlist => OpenFiles::media("Add to Playlist"),
            Self::PlaylistFolders => OpenFiles::folders("Add Folders to Playlist", true),
            Self::ExternalTrack(track) => track.picker(),
        }
    }
}

pub(crate) struct OpenFiles {
    pub(crate) title: &'static str,
    pub(crate) mode: SelectionMode,
}

pub(crate) enum SelectionMode {
    Media,
    Folders {
        multiple: bool,
    },
    Track {
        kind: TrackFile,
        directory: Option<PathBuf>,
    },
    PlaylistSubtitles {
        directory: Option<PathBuf>,
    },
}

pub(crate) struct FileFilter<'a> {
    pub(crate) label: &'static str,
    pub(crate) extensions: Vec<&'static str>,
    pub(crate) directory: Option<&'a Path>,
}

impl OpenFiles {
    fn media(title: &'static str) -> Self {
        Self {
            title,
            mode: SelectionMode::Media,
        }
    }

    pub(crate) fn folders(title: &'static str, multiple: bool) -> Self {
        Self {
            title,
            mode: SelectionMode::Folders { multiple },
        }
    }

    pub(crate) fn filter(&self) -> Option<FileFilter<'_>> {
        match &self.mode {
            SelectionMode::Track { kind, directory } => Some(FileFilter {
                label: kind.filter_name(),
                extensions: kind.extensions().collect(),
                directory: directory.as_deref(),
            }),
            SelectionMode::PlaylistSubtitles { directory } => Some(FileFilter {
                label: "Subtitles",
                extensions: riina_core::file_selection::SUPPORTED_SUBTITLE_EXTENSIONS.to_vec(),
                directory: directory.as_deref(),
            }),
            SelectionMode::Media | SelectionMode::Folders { .. } => None,
        }
    }

    pub(crate) fn allows_multiple(&self) -> bool {
        matches!(
            self.mode,
            SelectionMode::Media
                | SelectionMode::Folders { multiple: true }
                | SelectionMode::PlaylistSubtitles { .. }
        )
    }
}

pub(crate) fn dispatch_selection(
    app: &PlayerWindow,
    purpose: Purpose,
    paths: Vec<String>,
    sender: riina_mpv::CommandSender,
    display: Option<PlayerDisplay>,
) -> Result<(), String> {
    match purpose {
        Purpose::Media(picker) => {
            remember_selected_paths(app, &paths);
            media_open::file_dialog_selection(
                app,
                paths,
                matches!(picker, MediaPicker::FilesAlternative),
                sender,
                display.map(media_open::SelectionDisplay::from),
            );
            Ok(())
        }
        Purpose::Playlist | Purpose::PlaylistFolders => {
            crate::player::playlist_edits::add_files(app, &sender, paths)
        }
        Purpose::ExternalTrack(track) => track.attach(app, paths, &sender),
    }
}

pub(crate) fn remember_selected_paths(app: &PlayerWindow, paths: &[String]) {
    let rows = paths
        .iter()
        .map(|path| slint::SharedString::from(path.as_str()))
        .collect::<Vec<_>>();
    app.invoke_remember_recent_paths(slint::ModelRc::new(slint::VecModel::from(rows)));
}
