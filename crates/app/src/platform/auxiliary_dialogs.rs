//! Dialogs retain their real native owner until selection or cancellation.
use crate::{platform::PlatformError, ui_dialogs::SaveFile};
use slint::winit_030::winit::window::Window;
use std::{path::PathBuf, sync::Arc};

const SERVICE: &str = "file dialog";

pub(crate) fn pick_folder(
    owner: Arc<Window>,
    title: slint::SharedString,
    complete: impl FnOnce(Result<Option<String>, String>) + Send + 'static,
) -> Result<(), PlatformError> {
    #[cfg(target_os = "windows")]
    {
        run_picker(
            owner,
            move |token| super::file_dialog::pick_folder(token, title),
            move |result| complete(result.map_err(String::from)),
        )
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        slint::spawn_local(async move {
            let selection = rfd::AsyncFileDialog::new()
                .set_title(title)
                .set_parent(owner.as_ref())
                .pick_folder()
                .await;
            let result = selection
                .map(|folder| {
                    folder
                        .path()
                        .to_str()
                        .map(str::to_owned)
                        .ok_or_else(|| "The path contains invalid Unicode".to_owned())
                })
                .transpose();
            complete(result);
        })
        .map(|_| ())
        .map_err(|error| PlatformError::failed(SERVICE, error))
    }
}

pub(crate) async fn save_file(
    owner: Arc<Window>,
    file: SaveFile,
) -> Result<Option<PathBuf>, PlatformError> {
    #[cfg(target_os = "windows")]
    {
        let (complete, chosen) = tokio::sync::oneshot::channel();
        run_picker(
            owner,
            move |token| super::file_dialog::save_destination(token, &file),
            move |result| {
                // The requester may have stopped waiting; the reply then has no recipient.
                let _ = complete.send(result);
            },
        )?;
        chosen.await.map_err(|_| {
            PlatformError::failed(SERVICE, "The file picker closed without returning a result")
        })?
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        Ok(save_destination(&owner, file).await)
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) async fn save_destination(owner: &Window, file: SaveFile) -> Option<PathBuf> {
    let extensions: Vec<_> = file.extensions().collect();
    rfd::AsyncFileDialog::new()
        .set_parent(owner)
        .set_title(file.title.as_str())
        .add_filter(file.filter.as_str(), &extensions)
        .set_file_name(file.name)
        .save_file()
        .await
        .map(|file| file.path().to_path_buf())
}

#[cfg(target_os = "windows")]
fn run_picker<T: Send + 'static>(
    owner: Arc<Window>,
    choose: impl FnOnce(&super::file_dialog::DialogOwner) -> Result<Option<T>, PlatformError>
    + Send
    + 'static,
    complete: impl FnOnce(Result<Option<T>, PlatformError>) + Send + 'static,
) -> Result<(), PlatformError> {
    use slint::winit_030::winit::platform::windows::WindowExtWindows;
    let token = super::file_dialog::DialogOwner::new(owner.clone())?;
    let was_enabled = super::file_dialog::window_enabled(&owner);
    owner.set_enable(false);
    let restore = owner.clone();
    let started = crate::background::spawn_named("riina-auxiliary-picker", move || {
        let result = choose(&token);
        // The window may close before deferred UI work can be delivered.
        let _ = slint::invoke_from_event_loop(move || {
            owner.set_enable(was_enabled);
            if was_enabled {
                owner.focus_window();
            }
            complete(result);
        });
    });
    if let Err(error) = started {
        restore.set_enable(was_enabled);
        return Err(PlatformError::failed(SERVICE, error));
    }
    Ok(())
}
