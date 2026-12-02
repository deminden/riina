//! Keep the playlist selection on the source while the native desktop owns the drag.
use super::catalog::selected_playlist_rows;
use crate::{PlayerWindow, file_actions::local_media_path};
use riina_core::media_reference::validate_network_url;
use riina_ui::{PlayerSidebarActions, PlayerSidebarState, PlaylistInteraction};
#[cfg(target_os = "linux")]
use slint::Model;
use slint::{
    ComponentHandle, LogicalPosition, ModelRc, SharedString, VecModel,
    winit_030::winit::event::WindowEvent,
};

pub(super) fn window_event(
    app: &slint::Weak<PlayerWindow>,
    window: &slint::Window,
    event: &WindowEvent,
) -> bool {
    #[cfg(target_os = "linux")]
    if cancel_x11(window, event) {
        return true;
    }
    if is_boundary(window, event)
        && let Some(app) = app.upgrade()
        && let Some(selection) = capture_selection(&app)
    {
        begin(&app, selection);
    }
    false
}

#[cfg(target_os = "windows")]
fn is_boundary(_: &slint::Window, event: &WindowEvent) -> bool {
    // Winit reports the boundary before Slint cancels its grabbed row.
    matches!(event, WindowEvent::CursorLeft { .. })
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn is_boundary(window: &slint::Window, event: &WindowEvent) -> bool {
    #[cfg(target_os = "linux")]
    if matches!(event, WindowEvent::CursorLeft { .. }) {
        return crate::platform::desktop_drop::x11_window_id(window).is_some();
    }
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

#[cfg(target_os = "linux")]
fn cancel_x11(window: &slint::Window, event: &WindowEvent) -> bool {
    use slint::winit_030::winit::keyboard::{Key, NamedKey};
    let escape = matches!(event, WindowEvent::KeyboardInput { event, .. }
        if event.state.is_pressed() && event.logical_key == Key::Named(NamedKey::Escape));
    if (escape || matches!(event, WindowEvent::CloseRequested | WindowEvent::Destroyed))
        && let Some(id) = crate::platform::desktop_drop::x11_window_id(window)
    {
        let cancelled = crate::platform::desktop_drop::cancel_playlist_drag(id);
        return escape && cancelled;
    }
    false
}

struct Selection {
    generation: i32,
    #[cfg(target_os = "linux")]
    token: SharedString,
    tokens: Vec<SharedString>,
    paths: Vec<String>,
}

fn capture_selection(app: &PlayerWindow) -> Option<Selection> {
    let interaction = app.global::<PlaylistInteraction>();
    if !interaction.get_playlist_drag_active() {
        return None;
    }
    let selected_token = interaction.get_playlist_drag_token();
    let rows = selected_playlist_rows(app, &selected_token);
    let paths = transferable_paths(rows.iter().map(|row| row.path.as_str()))?;
    (!paths.is_empty()).then(|| Selection {
        generation: app.get_media_request_generation(),
        #[cfg(target_os = "linux")]
        token: selected_token,
        tokens: rows.into_iter().map(|row| row.token).collect(),
        paths,
    })
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn begin(app: &PlayerWindow, selection: Selection) {
    #[cfg(target_os = "windows")]
    use crate::platform::PlaylistDrag;
    #[cfg(target_os = "macos")]
    use crate::platform::desktop_drop::MacPlaylistDrag as PlaylistDrag;

    let Some(drag) = PlaylistDrag::prepare(app.window()) else {
        return;
    };
    app.global::<PlaylistInteraction>()
        .invoke_cancel_playlist_drag();
    let owner = app.as_weak();
    let Selection {
        generation,
        tokens,
        paths,
    } = selection;
    let start = move |drag: PlaylistDrag| {
        let Some(app) = owner.upgrade() else {
            return;
        };
        if app.get_media_request_generation() != generation {
            return;
        }
        let returned = move |position| {
            if let Some(app) = owner.upgrade()
                && let Some(slot) = return_slot(&app, generation, position)
            {
                reorder(&app, tokens, slot);
            }
        };
        #[cfg(target_os = "windows")]
        let outcome = drag
            .run(&paths)
            .map(|position| {
                if let Some(position) = position {
                    returned(position);
                }
            })
            .map_err(|error| error.to_string());
        #[cfg(target_os = "macos")]
        let outcome = drag.run(&paths, returned);
        if let Err(error) = outcome {
            crate::diagnostics::report(&app, format!("Could not drag playlist entries: {error}"));
        }
    };
    #[cfg(target_os = "windows")]
    if let Err(error) = drag.post(start) {
        crate::diagnostics::report(app, format!("Could not start playlist drag: {error}"));
    }
    #[cfg(target_os = "macos")]
    slint::Timer::single_shot(std::time::Duration::ZERO, move || start(drag));
}

#[cfg(target_os = "linux")]
fn begin(
    app: &PlayerWindow,
    Selection {
        generation,
        token,
        tokens,
        paths,
    }: Selection,
) {
    let owner = app.as_weak();
    let capture = move |position| -> Option<crate::platform::desktop_drop::OpenDrop> {
        let app = owner.upgrade()?;
        let slot = usize::try_from(return_slot(&app, generation, position)?).ok()?;
        let rows = app.global::<riina_ui::PlayerCatalogState>().get_playlist();
        // The transfer can finish after the queue changes. Keep the row
        // that marked the insertion position when the user dropped.
        let anchor = if slot == rows.row_count() {
            None
        } else {
            Some(rows.row_data(slot)?.token)
        };
        Some(Box::new(move |_| {
            if let Some(app) = owner.upgrade()
                && app.get_media_request_generation() == generation
                && let Some(slot) = resolve_anchor(&app, anchor.as_ref())
            {
                reorder(&app, tokens, slot);
            }
        }))
    };
    if let Some(id) = crate::platform::desktop_drop::x11_window_id(app.window()) {
        match crate::platform::desktop_drop::start_playlist_drag(id, &paths, capture) {
            Ok(true) => app
                .global::<PlaylistInteraction>()
                .invoke_cancel_playlist_drag(),
            Ok(false) => {}
            Err(error) => {
                crate::diagnostics::report(app, format!("Could not drag playlist entries: {error}"))
            }
        }
    } else if crate::platform::is_wayland_window(app.window()) {
        crate::platform::wayland_drop::request_playlist_drag(
            app,
            &paths,
            move |app| {
                let interaction = app.global::<PlaylistInteraction>();
                if app.get_media_request_generation() != generation
                    || !interaction.get_playlist_drag_active()
                    || interaction.get_playlist_drag_token() != token
                {
                    return false;
                }
                interaction.invoke_cancel_playlist_drag();
                true
            },
            capture,
        );
    }
}

#[cfg(target_os = "linux")]
fn resolve_anchor(app: &PlayerWindow, anchor: Option<&SharedString>) -> Option<i32> {
    let rows = app.global::<riina_ui::PlayerCatalogState>().get_playlist();
    let index = match anchor {
        Some(token) => rows.iter().position(|row| row.token == *token)?,
        None => rows.row_count(),
    };
    i32::try_from(index).ok()
}

fn return_slot(app: &PlayerWindow, generation: i32, position: LogicalPosition) -> Option<i32> {
    if app.get_media_request_generation() != generation || !app.window().is_visible() {
        return None;
    }
    let slot = app
        .global::<PlayerSidebarState>()
        .invoke_playlist_drop_slot(position.x, position.y);
    (slot >= 0).then_some(slot)
}

fn reorder(app: &PlayerWindow, tokens: Vec<SharedString>, slot: i32) {
    app.global::<PlayerSidebarActions>()
        .invoke_reorder_playlist(ModelRc::new(VecModel::from(tokens)), slot);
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
