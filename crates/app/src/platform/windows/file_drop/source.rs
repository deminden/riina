//! Hand a playlist gesture to OLE once it leaves its owning player.
mod data;
mod message_loop;

pub(super) use message_loop::{cancel_posted_start, dispatch_posted_start};

use super::{ATTACHED, Apartment, Event, Key, Route, hwnd, queue, target_route};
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
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, GetCapture, ReleaseCapture, VIRTUAL_KEY, VK_LBUTTON, VK_RBUTTON,
            },
            WindowsAndMessaging::{GetClientRect, GetCursorPos, GetSystemMetrics, SM_SWAPBUTTON},
        },
    },
    core::{BOOL, HRESULT, IUnknown, Interface, implement},
};

thread_local! {
    static ACTIVE_SOURCE: RefCell<Option<Rc<DragState>>> = const { RefCell::new(None) };
}

pub(crate) struct PlaylistDrag {
    key: Key,
    primary_button: VIRTUAL_KEY,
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
        // SAFETY: this reads the current system mouse mapping without changing it.
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let primary_button = physical_primary_button(swapped);
        (key.button_outside(primary_button)
            && ACTIVE_SOURCE.with_borrow(Option::is_none)
            && !message_loop::start_is_pending())
        .then_some(Self {
            key,
            primary_button,
        })
    }

    pub(crate) fn post(self, start: impl FnOnce(Self) + 'static) -> windows::core::Result<()> {
        message_loop::post_start(self.key, move || start(self))
    }

    pub(crate) fn run(
        self,
        paths: &[String],
        returned: impl FnOnce(LogicalPosition),
    ) -> windows::core::Result<()> {
        let Some(route) =
            target_route(self.key).filter(|_| self.key.button_outside(self.primary_button))
        else {
            return Ok(());
        };
        let _apartment = Apartment::new()?;
        let payload = data::from_references(paths)?;
        let Some(active) = ActiveDrag::start(&route, &payload)? else {
            return Ok(());
        };
        let source: IDropSource = DropSource { key: self.key }.into();
        let _wake = message_loop::ModalWake::start()?;

        // SAFETY: the live source belongs to this GUI thread. Release only its mouse capture.
        unsafe {
            if GetCapture() == self.key.window() {
                // Fails only when no window holds the mouse capture.
                let _ = ReleaseCapture();
            }
        }
        let mut effect = DROPEFFECT::default();
        // SAFETY: the source and payload remain live across OLE's modal loop.
        let outcome = unsafe { DoDragDrop(&payload, &source, DROPEFFECT_COPY, &mut effect) };
        active.finish_return(outcome, effect, returned);
        outcome.ok()
    }
}

fn physical_primary_button(swapped: bool) -> VIRTUAL_KEY {
    // GetAsyncKeyState takes a physical button, unlike the window mouse messages.
    if swapped { VK_RBUTTON } else { VK_LBUTTON }
}

impl Key {
    fn button_outside(self, button: VIRTUAL_KEY) -> bool {
        let mut point = POINT::default();
        let mut bounds = RECT::default();
        // SAFETY: the addresses are writable and the key is checked against the live registration.
        unsafe {
            GetAsyncKeyState(i32::from(button.0)) < 0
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum OfferOrigin {
    External,
    PeerPlaylist,
    SourcePlaylist,
}

pub(super) fn classify_offer(key: Key, data: &IDataObject) -> OfferOrigin {
    let Some(source) = active_drag_for(data) else {
        return OfferOrigin::External;
    };
    if target_route(key).is_some_and(|route| source.owns(&route)) {
        OfferOrigin::SourcePlaylist
    } else {
        OfferOrigin::PeerPlaylist
    }
}

pub(super) fn record_return(key: Key, data: &IDataObject, point: POINT) -> bool {
    let Some(source) = active_drag_for(data) else {
        return false;
    };
    if !target_route(key).is_some_and(|route| source.owns(&route)) {
        return false;
    }
    source.returned.set(Some(Release { target: key, point }));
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
    returned: Cell<Option<Release>>,
}

impl DragState {
    fn owns(&self, route: &Rc<Route>) -> bool {
        self.route
            .upgrade()
            .is_some_and(|owner| Rc::ptr_eq(&owner, route))
    }
}

struct ActiveDrag(Rc<DragState>);

#[derive(Clone, Copy)]
struct Release {
    target: Key,
    point: POINT,
}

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

    fn take_release(&self) -> Option<Release> {
        self.0.returned.take()
    }

    fn finish_return(
        &self,
        outcome: HRESULT,
        effect: DROPEFFECT,
        returned: impl FnOnce(LogicalPosition),
    ) {
        if let Some(release) = self.take_release() {
            if let Some(position) = self.returned_position(release, outcome, effect) {
                // Resolve the slot while any temporary destination playlist is open.
                returned(position);
            }
            queue(release.target, Event::Finished);
        }
    }

    fn returned_position(
        &self,
        release: Release,
        outcome: HRESULT,
        effect: DROPEFFECT,
    ) -> Option<LogicalPosition> {
        if outcome != DRAGDROP_S_DROP || effect != DROPEFFECT_COPY {
            return None;
        }
        let target = target_route(release.target).filter(|route| self.0.owns(route))?;
        let scale = (target.scale)()?;
        Some(LogicalPosition::new(
            release.point.x as f32 / scale,
            release.point.y as f32 / scale,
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
