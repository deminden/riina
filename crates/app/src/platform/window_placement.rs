//! Show, hide, place and measure native windows.
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};

#[cfg_attr(target_os = "windows", path = "window_placement/windows.rs")]
#[cfg_attr(target_os = "macos", path = "window_placement/macos.rs")]
#[cfg_attr(target_os = "linux", path = "window_placement/linux.rs")]
mod native;
#[cfg(not(target_os = "windows"))]
mod system_placed;
pub(crate) use native::{
    center_auxiliary_window, conceal_until_placed, conceal_until_sized, hide_application,
    native_video_surface_signature, window_work_area,
};
#[cfg(target_os = "windows")]
pub(crate) use native::{player_window_center, settings_has_native_keyboard_focus};

pub(crate) fn track_plugin_pointer(
    app: &crate::PlayerWindow,
    window: &slint::Window,
    event: &slint::winit_030::winit::event::WindowEvent,
) {
    if let slint::winit_030::winit::event::WindowEvent::CursorMoved { position, .. } = event {
        let scale = f64::from(window.scale_factor());
        let x = position.x / scale;
        let y = (f64::from(window.size().height) - position.y) / scale;
        app.control_actions()
            .invoke_plugin_pointer_location(x as f32, y as f32);
    }
}

pub(crate) fn show_window(
    window: &(impl ComponentHandle + 'static),
) -> Result<(), slint::PlatformError> {
    window.show()?;
    native::track_shown_window(window);
    Ok(())
}

/// Apply the native minimize action to the window that owns a menu command.
pub(crate) fn minimize_window(window: &slint::Window) {
    window.with_winit_window(|window| window.set_minimized(true));
}

/// Toggle the platform's standard window zoom/maximize state.
pub(crate) fn toggle_zoom_window(window: &slint::Window) {
    window.with_winit_window(|window| window.set_maximized(!window.is_maximized()));
}

/// Place a new player on the remembered display when it is still connected.
pub(crate) fn center_player_window(
    window: &(impl slint::ComponentHandle + 'static),
    initial_position_configured: bool,
) {
    if !initial_position_configured {
        native::center_player_window(window);
    }
}

/// Center a player opened from another player on the display that owns it.
/// This avoids sending a new player to the primary display when its parent is
/// on another monitor.
pub(crate) fn center_player_window_for_owner(
    window: &(impl slint::ComponentHandle + 'static),
    owner: &(impl slint::ComponentHandle + 'static),
    initial_position_configured: bool,
) {
    if !initial_position_configured {
        native::center_auxiliary_window(window, owner);
    }
}

pub(crate) fn set_native_video_host_visible(
    host: Option<&slint::Weak<crate::NativeVideoHost>>,
    visible: bool,
) {
    let Some(host) = host.and_then(slint::Weak::upgrade) else {
        return;
    };
    // The native presentation retains this Winit handle for mpv's HWND
    // lifetime. Toggle the OS surface directly so Slint does not keep it shown.
    host.window()
        .with_winit_window(|window| window.set_visible(visible));
}
