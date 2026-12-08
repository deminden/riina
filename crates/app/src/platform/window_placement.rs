//! Show, hide, place and measure native windows.
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};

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
    #[cfg(target_os = "macos")]
    super::macos::edit_menu::track(window);
    #[cfg(target_os = "linux")]
    {
        super::unix::visibility::track(window);
        super::unix::visibility::request_wayland_first_frame(window.window());
    }
    Ok(())
}

pub(crate) fn hide_application() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        // Minimizing the taskbar owners also hides their video and controls.
        super::windows::bring_to_front::minimize_all_riina_windows().map_err(String::from)
    }
    #[cfg(target_os = "macos")]
    {
        let main_thread = objc2::MainThreadMarker::new()
            .ok_or_else(|| "Application hiding requires the main thread".to_owned())?;
        objc2_app_kit::NSApplication::sharedApplication(main_thread).hide(None);
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        super::unix::visibility::minimize_all();
        Ok(())
    }
}

/// Apply the native minimize action to the window that owns a menu command.
pub(crate) fn minimize_window(window: &slint::Window) {
    window.with_winit_window(|window| window.set_minimized(true));
}

/// Toggle the platform's standard window zoom/maximize state.
pub(crate) fn toggle_zoom_window(window: &slint::Window) {
    window.with_winit_window(|window| window.set_maximized(!window.is_maximized()));
}

/// Give newly created auxiliary windows a predictable first position on Windows.
pub(crate) fn center_auxiliary_window(
    window: &(impl slint::ComponentHandle + 'static),
    owner: &(impl slint::ComponentHandle + 'static),
) {
    #[cfg(target_os = "windows")]
    super::windows::window_position::center_auxiliary_window(window, owner);
    #[cfg(not(target_os = "windows"))]
    let _ = (window, owner);
}

/// Place a new player on the remembered display when it is still connected.
pub(crate) fn center_player_window(
    window: &(impl slint::ComponentHandle + 'static),
    initial_position_configured: bool,
) {
    #[cfg(target_os = "windows")]
    if !initial_position_configured {
        super::windows::window_position::center_window(window);
    }
    #[cfg(not(target_os = "windows"))]
    if !initial_position_configured {
        super::player_screen::prefer_saved_display(window);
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
    #[cfg(target_os = "windows")]
    if !initial_position_configured {
        super::windows::window_position::center_auxiliary_window(window, owner);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, owner, initial_position_configured);
}

/// Return the owning window's screen-space center for a new native player.
#[cfg(target_os = "windows")]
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
    #[cfg(target_os = "windows")]
    {
        window
            .with_winit_window(super::windows::window_position::work_area)
            .flatten()
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        None
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn settings_has_native_keyboard_focus(window: &slint::Window) -> bool {
    window
        .with_winit_window(super::windows::window_position::has_native_keyboard_focus)
        .unwrap_or(false)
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

/// Identify the aligned embedded video surface that is currently visible.
/// A replacement HWND restarts the Windows handoff stability interval.
pub(crate) fn native_video_surface_signature(window: &slint::Window) -> Option<u64> {
    #[cfg(target_os = "windows")]
    {
        window
            .with_winit_window(super::windows::window_geometry::native_video_surface_signature)
            .flatten()
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        None
    }
}
