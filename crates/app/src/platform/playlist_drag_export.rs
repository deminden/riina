//! Keep the playlist selection on the source while the native desktop owns the drag.
use crate::{PlayerWindow, file_actions::local_media_path, player_ui::selected_playlist_rows};
use riina_core::media_reference::validate_network_url;
use slint::{ComponentHandle, LogicalPosition, SharedString, winit_030::winit::event::WindowEvent};

#[cfg_attr(target_os = "windows", path = "playlist_drag_export/windows.rs")]
#[cfg_attr(target_os = "macos", path = "playlist_drag_export/macos.rs")]
#[cfg_attr(target_os = "linux", path = "playlist_drag_export/linux.rs")]
mod native;

pub(crate) fn window_event(
    app: &slint::Weak<PlayerWindow>,
    window: &slint::Window,
    event: &WindowEvent,
) -> bool {
    if native::cancel(window, event) {
        return true;
    }
    if native::is_boundary(window, event)
        && let Some(app) = app.upgrade()
        && let Some(selection) = capture_selection(&app)
    {
        native::begin(&app, selection);
    }
    false
}

/// Whether held-button motion has left the window frame.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn moved_outside(window: &slint::Window, event: &WindowEvent) -> bool {
    let WindowEvent::CursorMoved { position, .. } = event else {
        return false;
    };
    // The held button can still route motion to the source outside its frame.
    let size = window.size();
    position.x < 0.0
        || position.y < 0.0
        || position.x >= f64::from(size.width)
        || position.y >= f64::from(size.height)
}

struct Selection {
    generation: i32,
    tokens: Vec<SharedString>,
    paths: Vec<String>,
}

fn capture_selection(app: &PlayerWindow) -> Option<Selection> {
    let interaction = app.playlist_interaction();
    if !interaction.get_playlist_drag_active() {
        return None;
    }
    let selected_token = interaction.get_playlist_drag_token();
    let rows = selected_playlist_rows(app, &selected_token);
    let paths = transferable_paths(rows.iter().map(|row| row.path.as_str()))?;
    (!paths.is_empty()).then(|| Selection {
        generation: app.get_media_request_generation(),
        tokens: rows.into_iter().map(|row| row.token).collect(),
        paths,
    })
}

/// The dragged rows, ready to move to wherever the drag returns to the playlist.
#[cfg(any(target_os = "macos", target_os = "windows"))]
struct ReturnedRows {
    owner: slint::Weak<PlayerWindow>,
    generation: i32,
    tokens: Vec<SharedString>,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
impl ReturnedRows {
    fn place(self, position: LogicalPosition) {
        if let Some(app) = self.owner.upgrade()
            && let Some(slot) = return_slot(&app, self.generation, position)
        {
            reorder(&app, self.tokens, slot);
        }
    }
}

/// Run a prepared native drag of the captured rows unless the media changed first.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn drag_start<D: 'static>(
    app: &PlayerWindow,
    selection: Selection,
    run: impl FnOnce(D, &[String], ReturnedRows) -> Result<(), String> + 'static,
) -> impl FnOnce(D) + 'static {
    let owner = app.as_weak();
    let Selection {
        generation,
        tokens,
        paths,
    } = selection;
    move |drag: D| {
        let Some(app) = owner.upgrade() else {
            return;
        };
        if app.get_media_request_generation() != generation {
            return;
        }
        let rows = ReturnedRows {
            owner,
            generation,
            tokens,
        };
        if let Err(error) = run(drag, &paths, rows) {
            crate::diagnostics::report(&app, format!("Could not drag playlist entries: {error}"));
        }
    }
}

fn return_slot(app: &PlayerWindow, generation: i32, position: LogicalPosition) -> Option<i32> {
    if app.get_media_request_generation() != generation || !app.window().is_visible() {
        return None;
    }
    let slot = app
        .sidebar_state()
        .invoke_playlist_drop_slot(position.x, position.y);
    (slot >= 0).then_some(slot)
}

fn reorder(app: &PlayerWindow, tokens: Vec<SharedString>, slot: i32) {
    app.sidebar_actions()
        .invoke_reorder_playlist(riina_ui::row_model(tokens), slot);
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
