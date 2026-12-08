//! System appearance, accessibility and accent colours read for the player.
use crate::PlayerWindow;

#[cfg(any(target_os = "windows", test))]
pub(crate) fn update_hdr_display(app: &PlayerWindow, active: bool) {
    let video = app.playback_video();
    if video.get_hdr_display_active() != active {
        video.set_hdr_display_active(active);
        // Display observations arrive independently of playback snapshots,
        // including while paused or after switching Windows HDR off.
        app.invoke_refresh_hdr_output();
    }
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

pub(crate) fn configure_player_appearance(app: &PlayerWindow) {
    let appearance = app.appearance();
    appearance.set_system_reduce_motion(system_reduce_motion_enabled());
    appearance.set_platform_macos(cfg!(target_os = "macos"));
    appearance.set_platform_windows(cfg!(target_os = "windows"));
    #[cfg(target_os = "macos")]
    if let Some(main) = objc2::MainThreadMarker::new() {
        use objc2_app_kit::{NSApplication, NSUserInterfaceLayoutDirection};
        let direction = NSApplication::sharedApplication(main).userInterfaceLayoutDirection();
        app.layout_state()
            .set_right_to_left(direction == NSUserInterfaceLayoutDirection::RightToLeft);
    }
    #[cfg(target_os = "linux")]
    refresh_desktop_materials(app);
    #[cfg(target_os = "windows")]
    {
        appearance.set_system_materials_enabled(super::native_materials_enabled());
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
    super::video_materials::apply_system_policy(
        app,
        !super::unix::accessibility::system_high_contrast_enabled(),
    );
}

#[cfg(target_os = "linux")]
pub(crate) fn desktop_dark_preference() -> Option<bool> {
    super::unix::accessibility::system_dark_preference()
}

/// Read the platform motion preference outside the render callback.
pub(crate) fn system_reduce_motion_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        super::windows::accessibility::system_reduce_motion_enabled()
    }

    #[cfg(target_os = "macos")]
    {
        super::macos::system_reduce_motion_enabled()
    }

    #[cfg(target_os = "linux")]
    {
        super::unix::accessibility::system_reduce_motion_enabled()
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn windows_accent_color() -> Option<slint::Color> {
    let [alpha, red, green, blue] = super::windows::materials::native_accent_color()?;
    Some(slint::Color::from_argb_u8(alpha, red, green, blue))
}

#[cfg(target_os = "windows")]
pub(crate) fn windows_accent_foreground() -> Option<slint::Color> {
    let [_, red, green, blue] = super::windows::materials::native_accent_color()?;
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

#[cfg(not(target_os = "macos"))]
pub(crate) fn system_font_family_name() -> String {
    String::new()
}
