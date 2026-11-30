use crate::PlayerWindow;
use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSFont, NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
};
use objc2_foundation::{NSNotificationCenter, NSObjectProtocol, NSOperationQueue};
use slint::ComponentHandle;

/// Return AppKit's actual system font family so Slint can inherit native typography.
pub(crate) fn system_font_family_name() -> String {
    NSFont::systemFontOfSize(13.0)
        .familyName()
        .map_or_else(String::new, |family| family.to_string())
}

pub(crate) fn system_reduce_motion_enabled() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

pub(in crate::platform) struct DisplayMaterialObserver {
    center: Retained<NSNotificationCenter>,
    token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl DisplayMaterialObserver {
    pub(in crate::platform) fn install(app: &PlayerWindow) -> Option<Self> {
        MainThreadMarker::new()?;
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        let weak = app.as_weak();
        let callback = RcBlock::new(move |_| {
            if let Some(app) = weak.upgrade() {
                apply_material_policy(&app);
            }
        });
        // SAFETY: AppKit owns the notification name and the block runs on the
        // main queue, where the weak Slint window may be upgraded.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                None,
                Some(&NSOperationQueue::mainQueue()),
                &callback,
            )
        };
        apply_material_policy(app);
        Some(Self { center, token })
    }
}

impl Drop for DisplayMaterialObserver {
    fn drop(&mut self) {
        // SAFETY: unregister the token from the workspace center on the UI thread.
        unsafe { self.center.removeObserver(self.token.as_ref()) };
    }
}

fn apply_material_policy(app: &PlayerWindow) {
    let enabled = !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency();
    let appearance = app.global::<riina_ui::PlayerAppearance>();
    if appearance.get_system_materials_enabled() != enabled {
        appearance.set_system_materials_enabled(enabled);
        // A paused player needs a redraw to retire or recreate its blur sample.
        app.window().request_redraw();
    }
}
