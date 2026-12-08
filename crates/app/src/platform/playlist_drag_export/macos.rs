//! Hand a playlist drag to an AppKit dragging session once the cursor leaves the window.
use super::{Selection, drag_start, moved_outside};
use crate::PlayerWindow;
use slint::{ComponentHandle, winit_030::winit::event::WindowEvent};

/// AppKit cancels its dragging session itself, so no window event cancels it here.
pub(super) fn cancel(_window: &slint::Window, _event: &WindowEvent) -> bool {
    false
}

pub(super) fn is_boundary(window: &slint::Window, event: &WindowEvent) -> bool {
    moved_outside(window, event)
}

pub(super) fn begin(app: &PlayerWindow, selection: Selection) {
    use crate::platform::desktop_drop::MacPlaylistDrag as PlaylistDrag;

    let Some(drag) = PlaylistDrag::prepare(app.window()) else {
        return;
    };
    app.playlist_interaction().invoke_cancel_playlist_drag();
    let start = drag_start(app, selection, |drag: PlaylistDrag, paths, rows| {
        drag.run(paths, move |position| rows.place(position))
    });
    slint::Timer::single_shot(std::time::Duration::ZERO, move || start(drag));
}
