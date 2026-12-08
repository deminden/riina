//! System appearance, accessibility and accent colours read for the player.
use crate::PlayerWindow;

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
pub(crate) fn update_hdr_display(app: &PlayerWindow, active: bool) {
    let video = app.playback_video();
    if video.get_hdr_display_active() != active {
        video.set_hdr_display_active(active);
        // Display observations arrive independently of playback snapshots,
        // including while paused or after switching Windows HDR off.
        app.invoke_refresh_hdr_output();
    }
}

pub(crate) fn configure_player_appearance(app: &PlayerWindow) {
    let appearance = app.appearance();
    appearance.set_system_reduce_motion(system_reduce_motion_enabled());
    appearance.set_platform_macos(cfg!(target_os = "macos"));
    appearance.set_platform_windows(cfg!(target_os = "windows"));
    native::configure_player_appearance(app);
}
