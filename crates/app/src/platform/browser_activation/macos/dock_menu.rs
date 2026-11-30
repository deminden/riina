//! Connect the lazily loaded AppKit Dock menu to the application action target.

use super::LaunchTarget;
use objc2::{
    ClassType, DefinedClass, MainThreadOnly, define_class, rc::Weak, runtime::AnyObject, sel,
};
use objc2_app_kit::NSMenu;
use objc2_foundation::{NSObjectProtocol, NSString};
use std::cell::RefCell;

thread_local! {
    static TARGET: RefCell<Weak<LaunchTarget>> = RefCell::default();
    static MENU: RefCell<Weak<RiinaDockMenu>> = RefCell::default();
}

define_class!(
    #[unsafe(super(NSMenu))]
    #[name = "RiinaDockMenu"]
    #[thread_kind = MainThreadOnly]
    struct RiinaDockMenu;

    // SAFETY: NSMenu inherits NSObject's protocol implementation.
    unsafe impl NSObjectProtocol for RiinaDockMenu {}

    impl RiinaDockMenu {
        #[unsafe(method(awakeFromNib))]
        fn connect_launch_actions(&self) {
            // SAFETY: AppKit calls this method on the decoded main-thread menu.
            unsafe { let _: () = objc2::msg_send![super(self), awakeFromNib]; }
            let target = TARGET.with(|target| target.borrow().load());
            let Some(target) = target.filter(|target| !target.ivars().manager.is_quitting()) else {
                self.removeAllItems();
                return;
            };
            let labels = &target.ivars().menu_labels;
            let receiver: &AnyObject = &target;
            for item in self.itemArray().iter() {
                let (title, action) = match item.tag() {
                    1 => (&labels.open, sel!(riinaIdleOpen:)),
                    2 => (&labels.open_url, sel!(riinaIdleOpenURL:)),
                    _ => continue,
                };
                item.setTitle(&NSString::from_str(title.as_str()));
                // SAFETY: the registered launch target implements these actions
                // and remains owned until the Dock menu is cleared.
                unsafe {
                    item.setTarget(Some(receiver));
                    item.setAction(Some(action));
                }
            }
            MENU.with(|menu| menu.replace(Weak::new(self)));
        }
    }
);

pub(super) fn install(target: &LaunchTarget) {
    // AppKit resolves the class by name when it loads AppleDockMenu from the bundle.
    let _ = RiinaDockMenu::class();
    TARGET.with(|slot| slot.replace(Weak::new(target)));
}

pub(crate) fn clear() {
    TARGET.with(|target| target.take());
    if let Some(menu) = MENU.with(|menu| menu.take().load()) {
        menu.removeAllItems();
    }
}
