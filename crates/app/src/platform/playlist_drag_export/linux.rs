//! Hand a playlist drag to an X11 or Wayland transfer once the cursor leaves the window.
use super::{Selection, moved_outside, reorder, return_slot};
use crate::PlayerWindow;
use slint::{ComponentHandle, Model, SharedString, winit_030::winit::event::WindowEvent};

pub(super) fn cancel(window: &slint::Window, event: &WindowEvent) -> bool {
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

pub(super) fn is_boundary(window: &slint::Window, event: &WindowEvent) -> bool {
    if matches!(event, WindowEvent::CursorLeft { .. }) {
        return crate::platform::desktop_drop::x11_window_id(window).is_some();
    }
    moved_outside(window, event)
}

pub(super) fn begin(
    app: &PlayerWindow,
    Selection {
        generation,
        tokens,
        paths,
    }: Selection,
) {
    // The drag started from this event, so the interaction still names its row.
    let token = app.playlist_interaction().get_playlist_drag_token();
    let owner = app.as_weak();
    let capture = move |position| -> Option<crate::platform::desktop_drop::OpenDrop> {
        let app = owner.upgrade()?;
        let slot = usize::try_from(return_slot(&app, generation, position)?).ok()?;
        let rows = app.catalog_state().get_playlist();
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
            Ok(true) => app.playlist_interaction().invoke_cancel_playlist_drag(),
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
                let interaction = app.playlist_interaction();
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

fn resolve_anchor(app: &PlayerWindow, anchor: Option<&SharedString>) -> Option<i32> {
    let rows = app.catalog_state().get_playlist();
    let index = match anchor {
        Some(token) => rows.iter().position(|row| row.token == *token)?,
        None => rows.row_count(),
    };
    i32::try_from(index).ok()
}
