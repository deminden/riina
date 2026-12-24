//! X11 and Wayland window bookkeeping; placement follows the remembered display.
use crate::platform::unix::visibility;

pub(crate) use super::system_placed::*;

pub(super) fn track_shown_window(window: &(impl slint::ComponentHandle + 'static)) {
    visibility::track(window);
    visibility::request_wayland_first_frame(window.window());
}

pub(crate) fn hide_application() -> Result<(), String> {
    visibility::minimize_all();
    Ok(())
}
