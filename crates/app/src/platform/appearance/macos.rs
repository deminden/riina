//! macOS accessibility settings and interface layout direction.
use crate::PlayerWindow;

/// Name the player surfaces accurately on each platform.
pub(crate) fn surface_material_title() -> &'static str {
    "Liquid Glass"
}

pub(super) fn configure_player_appearance(app: &PlayerWindow) {
    if let Some(main) = objc2::MainThreadMarker::new() {
        use objc2_app_kit::{NSApplication, NSUserInterfaceLayoutDirection};
        let direction = NSApplication::sharedApplication(main).userInterfaceLayoutDirection();
        app.layout_state()
            .set_right_to_left(direction == NSUserInterfaceLayoutDirection::RightToLeft);
    }
}

/// Read the platform motion preference outside the render callback.
pub(crate) fn system_reduce_motion_enabled() -> bool {
    crate::platform::macos::system_reduce_motion_enabled()
}
