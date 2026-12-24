//! AppKit window bookkeeping; placement follows the remembered display.

pub(crate) use super::system_placed::*;

pub(super) fn track_shown_window(window: &(impl slint::ComponentHandle + 'static)) {
    crate::platform::macos::edit_menu::track(window);
}

pub(crate) fn hide_application() -> Result<(), String> {
    let main_thread = objc2::MainThreadMarker::new()
        .ok_or_else(|| "Application hiding requires the main thread".to_owned())?;
    objc2_app_kit::NSApplication::sharedApplication(main_thread).hide(None);
    Ok(())
}
