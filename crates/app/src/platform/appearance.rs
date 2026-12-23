//! System appearance, accessibility and accent colours read for the player.
use crate::PlayerWindow;
#[cfg(any(target_os = "windows", test))]
use riina_core::color_output::DisplayColor;
use slint::ComponentHandle;

#[cfg_attr(target_os = "windows", path = "appearance/windows.rs")]
#[cfg_attr(target_os = "macos", path = "appearance/macos.rs")]
#[cfg_attr(target_os = "linux", path = "appearance/linux.rs")]
mod native;
#[cfg(not(target_os = "macos"))]
pub(crate) use native::system_font_family_name;
#[cfg(target_os = "linux")]
pub(crate) use native::{desktop_dark_preference, refresh_desktop_materials};
pub(crate) use native::{surface_material_title, system_reduce_motion_enabled};
#[cfg(target_os = "windows")]
pub(crate) use native::{windows_accent_color, windows_accent_foreground};

#[cfg(any(target_os = "windows", test))]
pub(crate) fn update_display_color(app: &PlayerWindow, color: DisplayColor) {
    if super::video_materials::display_color(app) != color {
        super::video_materials::set_display_color(app, color);
        // Display observations arrive independently of playback snapshots,
        // including while paused or after switching Windows HDR off.
        app.invoke_refresh_hdr_output();
    }
}

pub(crate) fn configure_player_appearance(app: &PlayerWindow) {
    let appearance = app.appearance();
    appearance.set_system_reduce_motion(system_reduce_motion_enabled());
    app.global::<riina_ui::Platform>()
        .set_kind(super::capabilities().platform);
    native::configure_player_appearance(app);
}
