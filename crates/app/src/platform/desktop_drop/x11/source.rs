//! Transfer a grabbed playlist row through the X server while the player stays responsive.
mod destination;
mod negotiation;
mod offer;
mod session;

use super::{
    OpenDrop, Point, Result,
    protocol::{Atoms, VERSION},
};
use crate::platform::clipboard::uri_list;
use slint::LogicalPosition;
use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use x11rb::protocol::xproto::Window;

type ReturnDrop = Box<dyn FnOnce(LogicalPosition) -> Option<OpenDrop>>;

struct Active {
    origin: Window,
    selection: Window,
    time: u32,
    cancel: Arc<AtomicBool>,
    return_drop: Option<ReturnDrop>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

pub(crate) fn start(
    origin: Window,
    paths: &[String],
    return_drop: impl FnOnce(LogicalPosition) -> Option<OpenDrop> + 'static,
) -> Result<bool> {
    if ACTIVE.with_borrow(Option::is_some) {
        return Ok(false);
    }
    let Some(uris) = uri_list::encode(paths) else {
        return Ok(false);
    };
    let Some(session) = session::Session::prepare(origin, uris)? else {
        return Ok(false);
    };
    let selection = session.offer.owner;
    let time = session.offer.time;
    let cancel = Arc::new(AtomicBool::new(false));
    let cancellation = cancel.clone();
    ACTIVE.set(Some(Active {
        origin,
        selection,
        time,
        cancel,
        return_drop: Some(Box::new(return_drop)),
    }));
    if let Err(error) = crate::background::spawn_named("riina-x11-drag-source", move || {
        if let Err(error) = session.run(&cancellation) {
            crate::diagnostics::warn!("X11 playlist transfer ended: {error}");
        }
        // Fails only after the event loop has closed, when the update has no recipient.
        let _ = slint::invoke_from_event_loop(move || retire(selection, time));
    }) {
        retire(selection, time);
        return Err(error.into());
    }
    Ok(true)
}

fn retire(selection: Window, time: u32) {
    ACTIVE.with_borrow_mut(|active| {
        active.take_if(|event| event.selection == selection && event.time == time);
    });
}

pub(crate) fn cancel(origin: Window) -> bool {
    ACTIVE.with_borrow(|active| {
        if let Some(active) = active.as_ref().filter(|drag| drag.origin == origin) {
            active.cancel.store(true, Ordering::Release);
            true
        } else {
            false
        }
    })
}

pub(super) fn capture_return(
    target: Window,
    selection: Window,
    time: u32,
    position: LogicalPosition,
) -> Option<Option<OpenDrop>> {
    let capture = ACTIVE.with_borrow_mut(|active| {
        let active = active.as_mut().filter(|drag| {
            drag.origin == target && drag.selection == selection && drag.time == time
        })?;
        Some(active.return_drop.take())
    })?;
    // Keep an invalidated local return from falling through to a file copy.
    Some(capture.and_then(|capture| capture(position)))
}
