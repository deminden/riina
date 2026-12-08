//! Hand a playlist drag to the OLE drag loop once the cursor leaves the window.
use super::{Selection, drag_start};
use crate::PlayerWindow;
use slint::{ComponentHandle, winit_030::winit::event::WindowEvent};

/// Windows cancels its drag loop itself, so no window event cancels it here.
pub(super) fn cancel(_window: &slint::Window, _event: &WindowEvent) -> bool {
    false
}

pub(super) fn is_boundary(_: &slint::Window, event: &WindowEvent) -> bool {
    // Winit reports the boundary before Slint cancels its grabbed row.
    matches!(event, WindowEvent::CursorLeft { .. })
}

pub(super) fn begin(app: &PlayerWindow, selection: Selection) {
    use crate::platform::PlaylistDrag;

    let Some(drag) = PlaylistDrag::prepare(app.window()) else {
        return;
    };
    app.playlist_interaction().invoke_cancel_playlist_drag();
    let start = drag_start(app, selection, |drag: PlaylistDrag, paths, rows| {
        drag.run(paths, move |position| rows.place(position))
            .map_err(|error| error.to_string())
    });
    if let Err(error) = drag.post(start) {
        crate::diagnostics::report(app, format!("Could not start playlist drag: {error}"));
    }
}
