//! Keep the keyboard profile authoritative when AppKit builds native menu items.

use block2::RcBlock;
use objc2::{MainThreadMarker, Message, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSApplication, NSEventModifierFlags, NSMenu, NSMenuDidAddItemNotification, NSMenuItem,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNumber, NSObjectProtocol, NSString,
};
use riina_ui::menu_alternate_title;
use std::ptr::NonNull;

pub(super) struct Observer {
    center: Retained<NSNotificationCenter>,
    token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl Observer {
    pub(super) fn new(main: MainThreadMarker, center: &NSNotificationCenter) -> Option<Self> {
        if !objc2::available!(macos = 12.0) {
            return None;
        }
        let index_key = NSString::from_str("NSMenuItemIndex");
        let added = RcBlock::new(move |notification: NonNull<NSNotification>| {
            if MainThreadMarker::new().is_none() {
                return;
            }
            // SAFETY: the center passes a valid notification for the callback.
            let notification = unsafe { notification.as_ref() };
            if let Some(item) = added_item(notification, &index_key) {
                configure_item(&item);
            }
        });
        // SAFETY: the block checks the main thread before reading AppKit objects.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(NSMenuDidAddItemNotification),
                None,
                None,
                &added,
            )
        };
        if let Some(menu) = NSApplication::sharedApplication(main).mainMenu() {
            for item in menu.itemArray().iter() {
                configure_item(&item);
            }
        }
        Some(Self {
            center: center.retain(),
            token,
        })
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        // SAFETY: this center supplied the retained observer token.
        unsafe { self.center.removeObserver(self.token.as_ref()) };
    }
}

fn added_item(notification: &NSNotification, key: &NSString) -> Option<Retained<NSMenuItem>> {
    let menu = notification.object()?.downcast::<NSMenu>().ok()?;
    let index = notification
        .userInfo()?
        .objectForKey(key)?
        .downcast::<NSNumber>()
        .ok()?;
    let index = index.integerValue();
    (0..menu.numberOfItems())
        .contains(&index)
        .then(|| menu.itemAtIndex(index))
        .flatten()
}

fn configure_item(item: &NSMenuItem) {
    if !item.isSeparatorItem() && item.allowsAutomaticKeyEquivalentLocalization() {
        // An item can acquire a profile shortcut after its menu has been installed.
        item.setAllowsAutomaticKeyEquivalentLocalization(false);
    }
    configure_alternate(item);
    if let Some(submenu) = item.submenu() {
        for child in submenu.itemArray().iter() {
            configure_item(&child);
        }
    }
}

fn configure_alternate(item: &NSMenuItem) {
    // Muda replaces changed items. Each new copy carries the marker in its title,
    // so the active profile and AppKit's Option-key tracking stay independent.
    let title = item.title();
    if !title.is_empty()
        && title.characterAtIndex(0) == 0x1e
        && let Some(label) = menu_alternate_title(&title.to_string())
    {
        item.setTitle(&NSString::from_str(label));
        set_menu_alternate(item);
    }
}

pub(crate) fn set_menu_alternate(item: &NSMenuItem) {
    if item.keyEquivalent().is_empty() {
        item.setKeyEquivalentModifierMask(NSEventModifierFlags::Option);
    }
    item.setAlternate(true);
}
