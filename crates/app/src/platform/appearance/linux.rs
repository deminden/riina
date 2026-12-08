//! Desktop accessibility settings read through the freedesktop portal.
use crate::{PlayerWindow, platform::unix::accessibility};

/// Name the player surfaces accurately on each platform.
pub(crate) fn surface_material_title() -> &'static str {
    "Translucent Surfaces"
}

pub(super) fn configure_player_appearance(app: &PlayerWindow) {
    refresh_desktop_materials(app);
}

pub(crate) fn refresh_desktop_materials(app: &PlayerWindow) {
    crate::platform::video_materials::apply_system_policy(
        app,
        !accessibility::system_high_contrast_enabled(),
    );
}

pub(crate) fn desktop_dark_preference() -> Option<bool> {
    accessibility::system_dark_preference()
}

/// Read the platform motion preference outside the render callback.
pub(crate) fn system_reduce_motion_enabled() -> bool {
    accessibility::system_reduce_motion_enabled()
}

/// Linux uses Slint's default font family.
pub(crate) fn system_font_family_name() -> String {
    String::new()
}
