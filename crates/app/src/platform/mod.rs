//! Native services are isolated here; core state and the shared UI own behavior.
use crate::PlayerWindow;
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};
pub(crate) mod about_versions;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows", test))]
mod active_poll;
pub(crate) mod application_lifecycle;
pub(crate) mod application_settings;
pub(crate) mod auxiliary_dialogs;
pub(crate) mod browser_activation;
pub(crate) mod clipboard;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(crate) mod desktop_drop;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod desktop_recent;
pub(crate) mod display_blackout;
pub(crate) mod file_associations;
pub(crate) mod file_move;
mod file_reveal;
#[cfg(any(windows, target_os = "macos"))]
pub(crate) mod font_picker_window;
pub(crate) mod fullscreen_window;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod inactive_playback;
#[cfg(target_os = "linux")]
mod x11_property;
#[cfg(target_os = "linux")]
pub(crate) use unix::visibility::is_wayland_window;
pub(crate) mod key_presets;
pub(crate) mod language;
mod pip_session;
pub(crate) mod plugin_application;
pub(crate) mod plugin_dialogs;
pub(crate) use pip_session::PictureInPictureSession;
pub(crate) mod playback_power;
mod player_input;
pub(crate) mod player_thumbnails;
pub(crate) mod player_touch_bar;
pub(crate) mod playlist_menu;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
mod plugin_overlay;
mod plugin_page;
#[cfg(target_os = "macos")]
pub(crate) use player_input::native_key_position;
pub(crate) use player_input::{
    NativeMouseEvent, NativeScrollEvent, PlayerFocus, PlayerScrollMonitor, WinitWheelInput,
    batched_file_drops, bind_controller_alignment_feedback, bind_controller_arrow_pressure,
    cursor_in_client, file_drop_position, native_mouse_details, player_gesture_handler,
    winit_wheel_input,
};
mod plugin_presentation;
pub(crate) use plugin_presentation::{
    PluginMenuObservation, PluginOverlayDelivery, PluginPresenters, pump_plugin_webviews,
};
mod plugin_resources;
pub(crate) mod plugin_settings;
pub(crate) mod plugin_standalone;
pub(crate) mod plugin_text_encoding;
pub(crate) mod plugin_window;
pub(crate) mod preferences;
pub(crate) mod settings_file;
mod shared_video;
pub(crate) mod startup;
pub(crate) mod startup_input;
pub(crate) mod subtitle_color_panel;
pub(crate) mod text_edit;
pub(crate) mod text_recognition;
pub(crate) mod update_installer;
pub(crate) use shared_video::SharedVideoExtras;
pub(crate) mod player_screen;
pub(crate) mod system_media_session;
pub(crate) mod transition_cover;
pub(crate) mod window_document;
pub(crate) mod window_level;
mod window_materials;
#[cfg(target_os = "windows")]
pub(crate) use window_materials::enable_pip_acrylic;
pub(crate) use window_materials::{
    enable_about_acrylic, enable_font_picker_acrylic, enable_history_acrylic,
    enable_log_viewer_acrylic, enable_online_subtitles_acrylic, enable_preferences_mica,
    enable_video_filters_acrylic, enable_welcome_mica,
};
pub(crate) mod window_menu;
pub(crate) use system_media_session::SystemMediaSession;
pub(crate) mod video_adapter;
pub(crate) mod video_materials;
#[cfg(target_os = "linux")]
pub(crate) mod wayland_drop;
#[cfg(target_os = "linux")]
mod wayland_text_input;
#[cfg(target_os = "linux")]
pub(crate) use wayland_text_input::set_playlist_ime;
#[cfg(target_os = "linux")]
pub(crate) type PlaylistImeCommit = dyn Fn(&str);
pub(crate) mod window_sizing;
#[cfg(windows)]
pub(crate) mod windows_job;

#[cfg(any(target_os = "windows", test))]
pub(crate) fn update_hdr_display(app: &PlayerWindow, active: bool) {
    let video = app.global::<riina_ui::PlaybackVideoState>();
    if video.get_hdr_display_active() != active {
        video.set_hdr_display_active(active);
        // Display observations arrive independently of playback snapshots,
        // including while paused or after switching Windows HDR off.
        app.invoke_refresh_hdr_output();
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn show_fatal_error(title: &str, text: &str) {
    use ::windows::{
        Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
        core::PCWSTR,
    };
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let text: Vec<u16> = text
        .replace('\0', "�")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    // SAFETY: both UTF-16 strings are terminated and owned until the dialog returns.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn show_fatal_error(title: &str, text: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(title)
        .set_description(text)
        .show();
}

/// Name the player surfaces accurately on each platform. Windows uses
/// sampled-video compositing in playback; its Mica backdrop is separate from
/// these per-surface controls.
pub(crate) fn surface_material_title() -> &'static str {
    if cfg!(target_os = "macos") {
        "Liquid Glass"
    } else {
        "Translucent Surfaces"
    }
}

pub(crate) fn track_plugin_pointer(
    app: &crate::PlayerWindow,
    window: &slint::Window,
    event: &slint::winit_030::winit::event::WindowEvent,
) {
    use slint::ComponentHandle;
    if let slint::winit_030::winit::event::WindowEvent::CursorMoved { position, .. } = event {
        let scale = f64::from(window.scale_factor());
        let x = position.x / scale;
        let y = (f64::from(window.size().height) - position.y) / scale;
        app.global::<riina_ui::PlayerControlActions>()
            .invoke_plugin_pointer_location(x as f32, y as f32);
    }
}

pub(crate) fn show_window(
    window: &(impl ComponentHandle + 'static),
) -> Result<(), slint::PlatformError> {
    window.show()?;
    #[cfg(target_os = "macos")]
    macos::edit_menu::track(window);
    #[cfg(target_os = "linux")]
    {
        unix::visibility::track(window);
        unix::visibility::request_wayland_first_frame(window.window());
    }
    Ok(())
}

pub(crate) fn hide_application() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        // Minimizing the taskbar owners also hides their video and controls.
        windows::bring_to_front::minimize_all_riina_windows()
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
        unix::visibility::minimize_all();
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
    windows::window_position::center_auxiliary_window(window, owner);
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
        windows::window_position::center_window(window);
    }
    #[cfg(not(target_os = "windows"))]
    if !initial_position_configured {
        player_screen::prefer_saved_display(window);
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
        windows::window_position::center_auxiliary_window(window, owner);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, owner, initial_position_configured);
}

/// Return the owning window's screen-space center for a new native player.
#[cfg(target_os = "windows")]
pub(crate) fn player_window_center(window: &slint::Window) -> Option<(i32, i32)> {
    window
        .with_winit_window(|native| {
            let origin = native.outer_position().ok()?;
            let size = native.outer_size();
            Some((
                origin
                    .x
                    .saturating_add(i32::try_from(size.width / 2).unwrap_or(i32::MAX)),
                origin
                    .y
                    .saturating_add(i32::try_from(size.height / 2).unwrap_or(i32::MAX)),
            ))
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
            .with_winit_window(windows::window_position::work_area)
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
        .with_winit_window(windows::window_position::has_native_keyboard_focus)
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
            .with_winit_window(windows::window_geometry::native_video_surface_signature)
            .flatten()
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        None
    }
}

pub(crate) fn system_trash_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "Recycle Bin"
    } else {
        "Trash"
    }
}

/// Assign the stable Shell identity used by Windows automatic Jump Lists.
pub(crate) fn initialize_recent_documents() {
    #[cfg(target_os = "windows")]
    if let Err(error) = windows::recent_documents::initialize() {
        crate::diagnostics::warn!(
            "Could not register the player for Windows recent documents: {error}"
        );
    }
}

/// Add opened media to the platform's recent documents.
pub(crate) fn remember_recent_documents<'a>(
    references: impl IntoIterator<Item = &'a str>,
) -> std::io::Result<()> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        desktop_recent::remember(
            references
                .into_iter()
                .filter_map(crate::file_actions::local_media_path),
        )
    }
    #[cfg(target_os = "macos")]
    {
        macos::recent_documents::remember(references)
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn native_recent_documents() -> std::io::Result<Vec<riina_core::RecentMedia>> {
    let main = objc2::MainThreadMarker::new().ok_or_else(|| {
        std::io::Error::other("Recent documents must be read on the macOS main thread")
    })?;
    Ok(macos::recent_documents::snapshot(main))
}

/// Clear this application's native recent-document list where the OS supports it.
pub(crate) fn clear_recent_documents() -> std::io::Result<()> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        desktop_recent::clear()
    }
    #[cfg(target_os = "macos")]
    {
        macos::recent_documents::clear()
    }
}

pub(crate) fn finish_recent_document_clears() {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    desktop_recent::finish_clears();
}

/// Uses each operating system's mounted-volume metadata for IINA's remote-drive policy.
pub(crate) fn is_remote_volume(path: &std::path::Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::services::is_remote_volume(path)
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        unix::services::is_remote_volume(path)
    }
}

/// Resolves native path aliases before shared media discovery.
pub(crate) fn resolve_alias_path(path: &str) -> String {
    #[cfg(target_os = "macos")]
    {
        unix::services::resolve_alias_path(path)
    }
    #[cfg(target_os = "windows")]
    {
        windows::services::resolve_shortcut_path(std::path::Path::new(path))
            .map(|resolved| resolved.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_owned())
    }
    #[cfg(target_os = "linux")]
    {
        path.to_owned()
    }
}

pub(crate) fn configure_player_appearance(app: &PlayerWindow) {
    let appearance = app.global::<riina_ui::PlayerAppearance>();
    appearance.set_system_reduce_motion(system_reduce_motion_enabled());
    appearance.set_platform_macos(cfg!(target_os = "macos"));
    appearance.set_platform_windows(cfg!(target_os = "windows"));
    #[cfg(target_os = "macos")]
    if let Some(main) = objc2::MainThreadMarker::new() {
        use objc2_app_kit::{NSApplication, NSUserInterfaceLayoutDirection};
        let direction = NSApplication::sharedApplication(main).userInterfaceLayoutDirection();
        app.global::<riina_ui::PlayerLayoutState>()
            .set_right_to_left(direction == NSUserInterfaceLayoutDirection::RightToLeft);
    }
    #[cfg(target_os = "linux")]
    refresh_desktop_materials(app);
    #[cfg(target_os = "windows")]
    {
        appearance.set_system_materials_enabled(native_materials_enabled());
        if let Some(accent) = windows_accent_color() {
            appearance.set_windows_accent_color(accent);
        }
        if let Some(foreground) = windows_accent_foreground() {
            appearance.set_windows_accent_foreground(foreground);
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn refresh_desktop_materials(app: &PlayerWindow) {
    video_materials::apply_system_policy(app, !unix::accessibility::system_high_contrast_enabled());
}

#[cfg(target_os = "linux")]
pub(crate) fn desktop_dark_preference() -> Option<bool> {
    unix::accessibility::system_dark_preference()
}

/// Read the platform motion preference outside the render callback.
pub(crate) fn system_reduce_motion_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::accessibility::system_reduce_motion_enabled()
    }

    #[cfg(target_os = "macos")]
    {
        macos::system_reduce_motion_enabled()
    }

    #[cfg(target_os = "linux")]
    {
        unix::accessibility::system_reduce_motion_enabled()
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

pub fn is_http_url(value: &str) -> bool {
    validate_browser_url(value).is_ok()
}

pub fn open_http_url_in_browser(value: &str) -> std::io::Result<()> {
    let url = validate_browser_url(value)?;
    open_shell_url(&url)
}

pub(crate) fn plugin_email_link(address: &str) -> Option<url::Url> {
    let (user, domain) = address.split_once('@')?;
    if user.is_empty()
        || domain.is_empty()
        || address.chars().any(|c| c.is_whitespace() || c.is_control())
        || domain.contains(['@', '/', '\\', '?', '#', ':', '%'])
        || user.contains([',', ';', '<', '>'])
    {
        return None;
    }
    let domain = url::Url::parse(&format!("https://{domain}")).ok()?;
    let host = domain.domain()?;
    let user = url::form_urlencoded::byte_serialize(user.as_bytes()).collect::<String>();
    url::Url::parse(&format!("mailto:{user}@{host}")).ok()
}

pub(crate) fn open_plugin_contact_email(value: &str) -> std::io::Result<()> {
    let url = plugin_email_link(value).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Invalid author email address",
        )
    })?;
    open_shell_url(&url)
}

fn open_shell_url(url: &url::Url) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use ::windows::{
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
            core::{PCWSTR, w},
        };
        use std::os::windows::ffi::OsStrExt;
        let url: Vec<u16> = std::ffi::OsStr::new(url.as_str())
            .encode_wide()
            .chain(Some(0))
            .collect();
        // SAFETY: the normalized URL is valid UTF-16 and remains live through
        // this call; one URL argument avoids shell interpretation.
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(url.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        if result.0 as isize <= 32 {
            return Err(std::io::Error::other(
                "Could not open the URL with its system handler",
            ));
        }
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url.as_str())
            .spawn()?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(url.as_str())
            .spawn()?;
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = url;
        return Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "Opening browser URLs is unsupported on this platform",
        ));
    }
    Ok(())
}

fn validate_browser_url(value: &str) -> std::io::Result<url::Url> {
    let Some((scheme, remainder)) = value.split_once(':') else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Only absolute HTTP and HTTPS URLs can open in a browser",
        ));
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Only HTTP and HTTPS playlist entries can open in a browser",
        ));
    }
    let has_authority = remainder
        .strip_prefix("//")
        .and_then(|value| value.split(['/', '?', '#']).next())
        .is_some_and(|host| !host.is_empty());
    if !has_authority || value.trim() != value {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Only absolute HTTP and HTTPS URLs can open in a browser",
        ));
    }
    let url = url::Url::parse(value)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidInput, error))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Only HTTP and HTTPS playlist entries can open in a browser",
        ));
    }
    Ok(url)
}

#[cfg(test)]
mod browser_url_tests {
    use super::{is_http_url, validate_browser_url};

    #[test]
    fn browser_action_accepts_only_absolute_http_urls() {
        for value in [
            "https://example.com/watch?v=1",
            "http://localhost:8080/video",
            "HTTPS://EXAMPLE.COM/VIDEO",
        ] {
            assert!(is_http_url(value));
            assert!(validate_browser_url(value).is_ok());
        }
        for value in [
            "file:///C:/movie.mkv",
            "ftp://example.com/movie.mkv",
            "javascript:alert(1)",
            "https:///missing-host",
            "relative/path",
        ] {
            assert!(!is_http_url(value));
            assert!(validate_browser_url(value).is_err());
        }
    }
}

pub fn screenshot_directory(configured: Option<&str>) -> std::io::Result<std::path::PathBuf> {
    let directory = if let Some(path) = configured {
        if path == "~" || path.starts_with("~/") || path.starts_with("~\\") {
            let home = dirs::home_dir()
                .ok_or_else(|| std::io::Error::other("The home directory is unavailable"))?;
            if path == "~" {
                home
            } else {
                home.join(&path[2..])
            }
        } else {
            std::path::PathBuf::from(path)
        }
    } else {
        dirs::picture_dir()
            .ok_or_else(|| std::io::Error::other("The Pictures directory is unavailable"))?
            .join("Screenshots")
    };
    std::fs::create_dir_all(&directory)?;
    Ok(directory)
}

pub(crate) fn open_screenshot_directory(configured: Option<&str>) -> std::io::Result<()> {
    open_directory(&screenshot_directory(configured)?)
}

pub fn open_directory(path: &std::path::Path) -> std::io::Result<()> {
    open_associated_path(path)
}

pub(crate) fn open_associated_path(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use ::windows::{
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
            core::{PCWSTR, w},
        };
        use std::os::windows::ffi::OsStrExt;
        let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: the owned path is NUL-terminated and live through the call.
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(path.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        if result.0 as isize <= 32 {
            return Err(std::io::Error::other(
                "Could not open the associated application",
            ));
        }
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(program).arg(path).spawn()?;
    }
    Ok(())
}

pub fn reveal_file(path: &std::path::Path) -> std::io::Result<()> {
    reveal_files(&[path.to_path_buf()])
}

pub(crate) fn reveal_files(paths: &[std::path::PathBuf]) -> std::io::Result<()> {
    file_reveal::reveal_files(paths)
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
mod plugin_sidebar;
#[cfg(target_os = "linux")]
pub(crate) use plugin_sidebar::update_sidebar_window_focus;
#[cfg(not(target_os = "linux"))]
pub(crate) fn update_sidebar_window_focus(
    _: &slint::Weak<crate::PlayerWindow>,
    _: &slint::winit_030::winit::event::WindowEvent,
) {
}
#[cfg(target_os = "windows")]
mod windows;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub(crate) use plugin_sidebar::PluginSidebarPresenter;
#[cfg(target_os = "linux")]
pub(crate) use plugin_sidebar::pump_linux_webview_events;
#[cfg(target_os = "windows")]
pub(crate) use windows::file_drop::PlaylistDrag;
#[cfg(all(test, target_os = "windows"))]
pub(crate) use windows::file_drop::exercise_playlist_drop_callbacks;
#[cfg(target_os = "windows")]
pub(crate) use windows::materials::native_materials_enabled;
#[cfg(target_os = "windows")]
pub(crate) fn windows_accent_color() -> Option<slint::Color> {
    let [alpha, red, green, blue] = windows::materials::native_accent_color()?;
    Some(slint::Color::from_argb_u8(alpha, red, green, blue))
}
#[cfg(target_os = "windows")]
pub(crate) fn windows_accent_foreground() -> Option<slint::Color> {
    let [_, red, green, blue] = windows::materials::native_accent_color()?;
    let linear = |channel: u8| {
        let channel = f64::from(channel) / 255.0;
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue);
    let foreground = if luminance > 0.179 { 0 } else { 255 };
    Some(slint::Color::from_argb_u8(
        255, foreground, foreground, foreground,
    ))
}
#[cfg(target_os = "macos")]
pub(crate) use macos::SessionExtras;
#[cfg(target_os = "linux")]
pub(crate) use unix::SessionExtras;
#[cfg(target_os = "windows")]
pub(crate) use windows::SessionExtras;
#[cfg(target_os = "windows")]
pub(crate) use windows::{
    NativePresentation, NativeVideoMaterialCapture, file_dialog, save_file_dialog, select_files,
    services::*, window_sizing::WindowSizing,
};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::file_panel::choose_media as choose_application_media;
#[cfg(target_os = "macos")]
pub(crate) use macos::{
    ControlGesture, GesturePhase, MacPictureInPicture, MacPluginMenuObserver, RemoteMediaAction,
    SystemMediaControls, control_gesture, display_identity, icc_profile_for_window,
};
#[cfg(target_os = "macos")]
use macos::{MediaEvent, SystemActivity};

#[cfg(target_os = "macos")]
pub(crate) use macos::system_font_family_name;

#[cfg(not(target_os = "macos"))]
pub(crate) fn system_font_family_name() -> String {
    String::new()
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod unix;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) use unix::{NativePresentation, save_file_dialog, select_files, services::*};
