//! Reuse an auxiliary window while it is open and release it once closed.
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};

/// The window held in `slot`, or a new one from `create`; `true` when created.
pub(crate) fn reuse_or_create<T: ComponentHandle, E>(
    slot: &RefCell<Option<T>>,
    create: impl FnOnce() -> Result<T, E>,
) -> Result<(T, bool), E> {
    let existing = slot.borrow().as_ref().map(ComponentHandle::clone_strong);
    match existing {
        Some(window) => Ok((window, false)),
        None => create().map(|window| (window, true)),
    }
}

/// Drop the window in `slot` after the current event, unless it is open again.
///
/// Slint keeps the native window and the graphics memory of a hidden window for
/// as long as its component exists, and hides a closed window only after its
/// close handler returns.
pub(crate) fn release_closed<O: 'static, T: 'static>(
    owner: &Rc<O>,
    slot: impl FnOnce(&O) -> &RefCell<Option<T>> + 'static,
    window: impl Fn(&T) -> &slint::Window + 'static,
) {
    let owner = Rc::downgrade(owner);
    // When the event loop has ended, the window goes with its owner.
    let _ = slint::spawn_local(async move {
        let Some(owner) = owner.upgrade() else {
            return;
        };
        let closed = slot(&owner)
            .borrow_mut()
            .take_if(|contents| !window(contents).is_visible());
        // Dropping a component runs code that can reach the slot again.
        drop(closed);
    });
}

/// Needs an event loop, so the player glue test runs it.
#[cfg(test)]
pub(crate) fn exercise_release(
    drain: impl Fn() -> Result<(), Box<dyn std::error::Error>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let slot = Rc::new(RefCell::new(Some(crate::MediaOpenErrorWindow::new()?)));
    let weak = slot.borrow().as_ref().map(ComponentHandle::as_weak);
    let gone = || weak.as_ref().is_some_and(|weak| weak.upgrade().is_none());
    let release = || release_closed(&slot, |slot| slot, ComponentHandle::window);
    let show = || {
        slot.borrow()
            .as_ref()
            .map(ComponentHandle::show)
            .transpose()
    };
    let hide = || {
        slot.borrow()
            .as_ref()
            .map(ComponentHandle::hide)
            .transpose()
    };

    show()?;
    hide()?;
    release();
    assert!(!gone(), "The current event can still use the window");
    show()?;
    drain()?;
    assert!(!gone(), "A window opened again stays");

    hide()?;
    release();
    drain()?;
    assert!(gone(), "A closed window is released");
    Ok(())
}
