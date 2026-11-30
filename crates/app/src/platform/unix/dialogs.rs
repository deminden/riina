use crate::{
    NativeVideoHost, PlayerWindow, WelcomeWindow,
    ui_dialogs::{OpenFiles, SaveFile, SelectionMode, picker_window},
};
use slint::{ComponentHandle, winit_030::winit::window::Window};
use std::{future::Future, path::PathBuf, sync::Arc};

pub(crate) fn select_files(
    app: &PlayerWindow,
    _host: Option<slint::Weak<NativeVideoHost>>,
    welcome: Option<slint::Weak<WelcomeWindow>>,
    picker: OpenFiles,
    complete: impl FnOnce(&PlayerWindow, Result<Option<Vec<String>>, String>) + 'static,
) {
    start(
        app,
        welcome,
        move |owner| async move {
            #[cfg(target_os = "macos")]
            if matches!(picker.mode, SelectionMode::Media) {
                return crate::platform::choose_application_media(picker.title, Some(&owner)).await;
            }
            let mut dialog = rfd::AsyncFileDialog::new()
                .set_parent(owner.as_ref())
                .set_title(picker.title);
            if let Some(filter) = picker.filter() {
                dialog = dialog.add_filter(filter.label, &filter.extensions);
                if let Some(directory) = filter.directory {
                    dialog = dialog.set_directory(directory);
                }
            }
            let files = match (&picker.mode, picker.allows_multiple()) {
                (SelectionMode::Folders { .. }, true) => {
                    dialog.pick_folders().await.unwrap_or_default()
                }
                (SelectionMode::Folders { .. }, false) => {
                    dialog.pick_folder().await.into_iter().collect()
                }
                (_, true) => dialog.pick_files().await.unwrap_or_default(),
                (_, false) => dialog.pick_file().await.into_iter().collect(),
            };
            let paths = files
                .into_iter()
                .map(|file| {
                    file.path()
                        .to_str()
                        .map(str::to_owned)
                        .ok_or_else(|| "The path contains invalid Unicode".to_owned())
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok((!paths.is_empty()).then_some(paths))
        },
        complete,
    );
}

pub(crate) fn save_file_dialog(
    app: &PlayerWindow,
    _host: Option<slint::Weak<NativeVideoHost>>,
    file: SaveFile,
    complete: impl FnOnce(&PlayerWindow, Result<Option<PathBuf>, String>) + 'static,
) {
    start(
        app,
        None,
        move |owner| async move {
            Ok(rfd::AsyncFileDialog::new()
                .set_parent(owner.as_ref())
                .set_title(file.title)
                .set_file_name(file.name)
                .add_filter(file.filter, &[file.extension])
                .save_file()
                .await
                .map(|file| file.path().to_path_buf()))
        },
        complete,
    );
}

fn start<T: 'static, F: Future<Output = Result<Option<T>, String>> + 'static>(
    app: &PlayerWindow,
    welcome: Option<slint::Weak<WelcomeWindow>>,
    pick: impl FnOnce(Arc<Window>) -> F + 'static,
    complete: impl FnOnce(&PlayerWindow, Result<Option<T>, String>) + 'static,
) {
    if app
        .global::<riina_ui::PlayerDialogState>()
        .get_dialog_open()
    {
        return;
    }
    app.global::<riina_ui::PlayerDialogState>()
        .set_dialog_open(true);
    app.global::<riina_ui::PlayerControlActions>()
        .invoke_activity();
    let weak = app.as_weak();
    let failure = weak.clone();
    let started = slint::spawn_local(async move {
        let Some(app) = weak.upgrade() else { return };
        let result = async {
            // Retain the real parent throughout the asynchronous native sheet or
            // portal request. Close requests remain gated by dialog_open.
            let owner = picker_window(&app, welcome.as_ref()).await?;
            pick(owner).await
        }
        .await;
        app.global::<riina_ui::PlayerDialogState>()
            .set_dialog_open(false);
        app.global::<riina_ui::PlayerControlActions>()
            .invoke_activity();
        complete(&app, result);
    });
    if let Err(error) = started
        && let Some(app) = failure.upgrade()
    {
        app.global::<riina_ui::PlayerDialogState>()
            .set_dialog_open(false);
        app.set_status(error.to_string().into());
    }
}
