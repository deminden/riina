//! Reuse an auxiliary window while it exists, creating it on first use.
use slint::ComponentHandle;
use std::cell::RefCell;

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
