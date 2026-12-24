//! Dialog intent is shared; each backend owns native presentation and modality.
use crate::{
    NativeVideoHost, PlayerWindow, WelcomeWindow, media_open, player::surface::PlayerDisplay,
};
use riina_ui::{FileDialogText, FilePurpose};
use slint::{
    ComponentHandle, SharedString,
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
    pub(crate) title: SharedString,
    pub(crate) name: String,
    pub(crate) filter: SharedString,
    pub(crate) extension: String,
    pub(crate) alternate_extensions: &'static [&'static str],
}

/// The title and file type name of a dialog, in the language of `window`.
pub(crate) fn dialog_text<T>(window: &T, purpose: FilePurpose) -> (SharedString, SharedString)
where
    T: ComponentHandle,
    for<'a> FileDialogText<'a>: slint::Global<'a, T>,
{
    let text = window.global::<FileDialogText>();
    (text.invoke_title(purpose), text.invoke_filter(purpose))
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
    let picker = purpose.picker(app);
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
                crate::diagnostics::notice(app, error);
            }
        }
    });
}

/// Reserve the player's single file-dialog slot and note the user's activity.
/// Returns false when a picker is already open, so queued shortcuts do nothing.
pub(crate) fn reserve_dialog(app: &PlayerWindow) -> bool {
    let dialog = app.dialog_state();
    if dialog.get_dialog_open() {
        return false;
    }
    dialog.set_dialog_open(true);
    app.control_actions().invoke_activity();
    true
}

/// Release a reservation whose picker task could not be scheduled.
pub(crate) fn abandon_dialog(app: &slint::Weak<PlayerWindow>, error: &impl std::fmt::Display) {
    if let Some(app) = app.upgrade() {
        app.dialog_state().set_dialog_open(false);
        crate::diagnostics::notice(&app, error.to_string());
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
    pub(crate) fn picker(&self, app: &PlayerWindow) -> OpenFiles {
        let open = |purpose, mode| {
            let (title, filter) = dialog_text(app, purpose);
            OpenFiles {
                title,
                filter,
                mode,
            }
        };
        let folders = SelectionMode::Folders { multiple: true };
        match self {
            Self::Media(MediaPicker::Files | MediaPicker::FilesAlternative) => {
                open(FilePurpose::OpenFile, SelectionMode::Media)
            }
            Self::Media(MediaPicker::Folders) => open(FilePurpose::OpenFolder, folders),
            Self::Playlist => open(FilePurpose::AddToPlaylist, SelectionMode::Media),
            Self::PlaylistFolders => open(FilePurpose::AddFoldersToPlaylist, folders),
            Self::ExternalTrack(track) => open(track.purpose(), track.selection()),
        }
    }
}

pub(crate) struct OpenFiles {
    pub(crate) title: SharedString,
    pub(crate) filter: SharedString,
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
    pub(crate) label: &'a str,
    pub(crate) extensions: Vec<&'static str>,
    pub(crate) directory: Option<&'a Path>,
}

impl OpenFiles {
    pub(crate) fn filter(&self) -> Option<FileFilter<'_>> {
        match &self.mode {
            SelectionMode::Track { kind, directory } => Some(FileFilter {
                label: &self.filter,
                extensions: kind.extensions().collect(),
                directory: directory.as_deref(),
            }),
            SelectionMode::PlaylistSubtitles { directory } => Some(FileFilter {
                label: &self.filter,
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
            crate::player::playlist_edits::add_files(app, &sender, paths).map_err(String::from)
        }
        Purpose::ExternalTrack(track) => track.attach(app, paths, &sender),
    }
}

pub(crate) fn remember_selected_paths(app: &PlayerWindow, paths: &[String]) {
    let rows = paths
        .iter()
        .map(|path| slint::SharedString::from(path.as_str()))
        .collect::<Vec<_>>();
    app.invoke_remember_recent_paths(riina_ui::row_model(rows));
}
