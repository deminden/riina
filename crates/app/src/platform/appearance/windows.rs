//! Windows accessibility settings, materials and accent colours.
use crate::{PlayerWindow, platform::windows};

/// Name the player surfaces accurately on each platform. Windows uses
/// sampled-video compositing in playback; its Mica backdrop is separate from
/// these per-surface controls.
pub(crate) fn surface_material_title() -> &'static str {
    "Translucent Surfaces"
}

pub(super) fn configure_player_appearance(app: &PlayerWindow) {
    let appearance = app.appearance();
    appearance.set_system_materials_enabled(crate::platform::native_materials_enabled());
    if let Some(accent) = windows_accent_color() {
        appearance.set_windows_accent_color(accent);
    }
    if let Some(foreground) = windows_accent_foreground() {
        appearance.set_windows_accent_foreground(foreground);
    }
}

/// Read the platform motion preference outside the render callback.
pub(crate) fn system_reduce_motion_enabled() -> bool {
    windows::accessibility::system_reduce_motion_enabled()
}

pub(crate) fn windows_accent_color() -> Option<slint::Color> {
    let [alpha, red, green, blue] = windows::materials::native_accent_color()?;
    Some(slint::Color::from_argb_u8(alpha, red, green, blue))
}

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

/// Windows uses Slint's default font family.
pub(crate) fn system_font_family_name() -> String {
    String::new()
}
