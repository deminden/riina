//! Apply desktop stacking without disturbing focus or geometry.

use slint::winit_030::winit::window::Window;

pub(crate) fn set(window: &Window, on_top: bool) {
    if super::fullscreen_window::owns_window_level(window) {
        return;
    }
    #[cfg(windows)]
    super::windows::window_position::set_on_top(window, on_top);
    #[cfg(not(windows))]
    {
        use slint::winit_030::winit::window::WindowLevel;
        window.set_window_level(if on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        });
    }
}
