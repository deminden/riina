//! Win32 window placement, work areas and the embedded video surface.
use crate::platform::windows::{
    bring_to_front, curtain::Curtain, native_window, window_geometry, window_position,
};
use slint::winit_030::WinitWindowAccessor;

/// Windows needs no bookkeeping after a window is shown.
pub(super) fn track_shown_window(_window: &(impl slint::ComponentHandle + 'static)) {}

pub(crate) fn hide_application() -> Result<(), String> {
    // Minimizing the taskbar owners also hides their video and controls.
    bring_to_front::minimize_all_riina_windows().map_err(String::from)
}

/// Keep a window that is about to be created out of sight until this is dropped.
pub(crate) fn conceal_until_placed<W: slint::ComponentHandle + 'static>(
    window: &W,
) -> impl Sized + use<W> {
    Curtain::close(window)
}

/// Keep an idle player that starts to open media out of sight until it has its size.
pub(crate) fn conceal_until_sized(host: &crate::NativeVideoHost, app: &crate::PlayerWindow) {
    native_window::conceal_until_sized(host, app);
}

/// Give newly created auxiliary windows a predictable first position on Windows.
pub(crate) fn center_auxiliary_window(
    window: &(impl slint::ComponentHandle + 'static),
    owner: &(impl slint::ComponentHandle + 'static),
) {
    window_position::center_auxiliary_window(window, owner);
}

pub(super) fn center_player_window(window: &(impl slint::ComponentHandle + 'static)) {
    window_position::center_window(window);
}

/// Return the owning window's screen-space center for a new native player.
pub(crate) fn player_window_center(
    window: &slint::Window,
) -> Option<riina_core::window_resize::ScreenPoint> {
    window
        .with_winit_window(|native| {
            let origin = native.outer_position().ok()?;
            let size = native.outer_size();
            Some(riina_core::window_resize::ScreenPoint {
                x: origin
                    .x
                    .saturating_add(i32::try_from(size.width / 2).unwrap_or(i32::MAX)),
                y: origin
                    .y
                    .saturating_add(i32::try_from(size.height / 2).unwrap_or(i32::MAX)),
            })
        })
        .flatten()
}

/// Read the taskbar-free monitor bounds for the native window on Windows.
pub(crate) fn window_work_area(
    window: &slint::Window,
) -> Option<riina_core::window_resize::ScreenRect> {
    window
        .with_winit_window(window_position::work_area)
        .flatten()
}

pub(crate) fn settings_has_native_keyboard_focus(window: &slint::Window) -> bool {
    window
        .with_winit_window(window_position::has_native_keyboard_focus)
        .unwrap_or(false)
}

/// Identify the aligned embedded video surface that is currently visible.
/// A replacement HWND restarts the Windows handoff stability interval.
pub(crate) fn native_video_surface_signature(window: &slint::Window) -> Option<u64> {
    window
        .with_winit_window(window_geometry::native_video_surface_signature)
        .flatten()
}
