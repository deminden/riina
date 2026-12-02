//! Keep the playlist selection on the source while the native desktop owns the drag.
use super::catalog::selected_playlist_rows;
use crate::{PlayerWindow, file_actions::local_media_path, platform::PlaylistDrag};
use riina_core::media_reference::validate_network_url;
use riina_ui::{PlayerSidebarActions, PlayerSidebarState, PlaylistInteraction};
use slint::{ComponentHandle, ModelRc, Timer, VecModel};
use std::time::Duration;

pub(super) fn begin(app: &PlayerWindow) {
    let interaction = app.global::<PlaylistInteraction>();
    if !interaction.get_playlist_drag_active() {
        return;
    }
    let Some(drag) = PlaylistDrag::prepare(app.window()) else {
        return;
    };
    let token = interaction.get_playlist_drag_token();
    let rows = selected_playlist_rows(app, &token);
    let Some(paths) = transferable_paths(rows.iter().map(|row| row.path.as_str())) else {
        return;
    };
    if paths.is_empty() {
        return;
    }
    interaction.invoke_cancel_playlist_drag();
    let tokens = rows.into_iter().map(|row| row.token).collect::<Vec<_>>();
    let owner = app.as_weak();
    let generation = app.get_media_request_generation();
    // Start the modal drag after the pointer-leave dispatch has unwound.
    Timer::single_shot(Duration::ZERO, move || {
        let Some(app) = owner.upgrade() else {
            return;
        };
        if app.get_media_request_generation() != generation {
            return;
        }
        match drag.run(&paths) {
            Ok(Some(position)) if app.get_media_request_generation() == generation => {
                let slot = app
                    .global::<PlayerSidebarState>()
                    .invoke_playlist_drop_slot(position.x, position.y);
                if slot >= 0 {
                    app.global::<PlayerSidebarActions>()
                        .invoke_reorder_playlist(ModelRc::new(VecModel::from(tokens)), slot);
                }
            }
            Ok(_) => {}
            Err(error) => crate::diagnostics::report(
                &app,
                format!("Could not drag playlist entries: {error}"),
            ),
        }
    });
}

fn transferable_paths<'a>(paths: impl Iterator<Item = &'a str>) -> Option<Vec<String>> {
    paths
        .map(|path| {
            if let Some(local) = local_media_path(path) {
                std::path::absolute(local)
                    .ok()?
                    .into_os_string()
                    .into_string()
                    .ok()
            } else {
                validate_network_url(path).ok().map(ToOwned::to_owned)
            }
        })
        .collect()
}
