//! Hand a playlist gesture to OLE once it leaves its owning player.
mod data;
mod message_loop;

pub(super) use message_loop::{cancel_posted_start, dispatch_posted_start};

use super::{ATTACHED, Apartment, Key, Route, hwnd, target_route};
use slint::{LogicalPosition, Window};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};
use windows::{
    Win32::{
        Foundation::{
            DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, POINT, RECT, S_OK,
        },
        Graphics::Gdi::ScreenToClient,
        System::{
            Com::IDataObject,
            Ole::{DROPEFFECT, DROPEFFECT_COPY, DoDragDrop, IDropSource, IDropSource_Impl},
            SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, GetCapture, ReleaseCapture, VK_LBUTTON},
            WindowsAndMessaging::{GetClientRect, GetCursorPos},
        },
    },
    core::{BOOL, HRESULT, IUnknown, Interface, implement},
};

thread_local! {
    static ACTIVE_SOURCE: RefCell<Option<Rc<DragState>>> = const { RefCell::new(None) };
}

pub(crate) struct PlaylistDrag {
    key: Key,
}

impl PlaylistDrag {
    pub(crate) fn prepare(window: &Window) -> Option<Self> {
        let hwnd = hwnd(window)?;
        let key = ATTACHED.with_borrow(|attached| {
            let entry = attached.get(&hwnd)?;
            Some(Key {
                hwnd,
                token: entry.token,
            })
        })?;
        (key.left_button_outside()
            && ACTIVE_SOURCE.with_borrow(Option::is_none)
            && !message_loop::start_is_pending())
        .then_some(Self { key })
    }

    pub(crate) fn post(self, start: impl FnOnce(Self) + 'static) -> windows::core::Result<()> {
        message_loop::post_start(self.key, move || start(self))
    }

    pub(crate) fn run(self, paths: &[String]) -> windows::core::Result<Option<LogicalPosition>> {
        let Some(route) = target_route(self.key).filter(|_| self.key.left_button_outside()) else {
            return Ok(None);
        };
        let _apartment = Apartment::new()?;
        let payload = data::from_references(paths)?;
        let Some(active) = ActiveDrag::start(&route, &payload)? else {
            return Ok(None);
        };
        let source: IDropSource = DropSource { key: self.key }.into();
        let _wake = message_loop::ModalWake::start()?;

        // SAFETY: the live source belongs to this GUI thread. Release only its mouse capture.
        unsafe {
            if GetCapture() == self.key.window() {
                let _ = ReleaseCapture();
            }
        }
        let mut effect = DROPEFFECT::default();
        // SAFETY: the source and payload remain live across OLE's modal loop.
        let outcome = unsafe { DoDragDrop(&payload, &source, DROPEFFECT_COPY, &mut effect) };
        outcome.ok()?;
        Ok(active.returned_position(outcome))
    }
}

impl Key {
    fn left_button_outside(self) -> bool {
        let mut point = POINT::default();
        let mut bounds = RECT::default();
        // SAFETY: the addresses are writable and the key is checked against the live registration.
        unsafe {
            GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0
                && GetCursorPos(&mut point).is_ok()
                && ScreenToClient(self.window(), &mut point).as_bool()
                && GetClientRect(self.window(), &mut bounds).is_ok()
                && (point.x < bounds.left
                    || point.x >= bounds.right
                    || point.y < bounds.top
                    || point.y >= bounds.bottom)
        }
    }
}

pub(super) fn is_playlist_export(data: &IDataObject) -> bool {
    active_drag_for(data).is_some()
}

pub(super) fn record_return(key: Key, data: &IDataObject, position: POINT) -> bool {
    let Some(source) = active_drag_for(data) else {
        return false;
    };
    if !target_route(key).is_some_and(|route| source.owns(&route)) {
        return false;
    }
    source.returned.set(Some(position));
    true
}

fn active_drag_for(data: &IDataObject) -> Option<Rc<DragState>> {
    // OLE can dispatch another data object's callback during the nested loop.
    // COM guarantees a canonical IUnknown pointer for the original object.
    let source = ACTIVE_SOURCE.with_borrow(Clone::clone)?;
    let identity = data.cast::<IUnknown>().ok()?;
    (source.data_identity.as_raw() == identity.as_raw()).then_some(source)
}

struct DragState {
    route: Weak<Route>,
    data_identity: IUnknown,
    returned: Cell<Option<POINT>>,
}

impl DragState {
    fn owns(&self, route: &Rc<Route>) -> bool {
        self.route
            .upgrade()
            .is_some_and(|owner| Rc::ptr_eq(&owner, route))
    }
}

struct ActiveDrag(Rc<DragState>);

impl ActiveDrag {
    fn start(route: &Rc<Route>, data: &IDataObject) -> windows::core::Result<Option<Self>> {
        let data_identity = data.cast::<IUnknown>()?;
        Ok(ACTIVE_SOURCE.with_borrow_mut(|current| {
            if current.is_some() {
                return None;
            }
            let state = Rc::new(DragState {
                route: Rc::downgrade(route),
                data_identity,
                returned: Cell::new(None),
            });
            *current = Some(state.clone());
            Some(Self(state))
        }))
    }

    fn returned_position(&self, outcome: HRESULT) -> Option<LogicalPosition> {
        let point = self.0.returned.take()?;
        if outcome != DRAGDROP_S_DROP {
            return None;
        }
        let scale = (self.0.route.upgrade()?.scale)()?;
        Some(LogicalPosition::new(
            point.x as f32 / scale,
            point.y as f32 / scale,
        ))
    }
}

impl Drop for ActiveDrag {
    fn drop(&mut self) {
        ACTIVE_SOURCE.with_borrow_mut(|source| {
            source.take();
        });
    }
}

#[implement(IDropSource)]
struct DropSource {
    key: Key,
}

impl IDropSource_Impl for DropSource_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() || target_route(self.key).is_none() {
            DRAGDROP_S_CANCEL
        } else if keys.0 & MK_LBUTTON.0 == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::exercise_playlist_drop_callbacks;
