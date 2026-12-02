//! Start OLE tracking outside Winit dispatch and keep Slint timers advancing.
use super::{Key, target_route};
use std::{cell::RefCell, sync::OnceLock};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::{KillTimer, PostMessageW, RegisterWindowMessageW, SetTimer},
    },
    core::{Error, Result, w},
};

struct PendingStart {
    key: Key,
    run: Box<dyn FnOnce()>,
}

thread_local! {
    static PENDING: RefCell<Option<PendingStart>> = const { RefCell::new(None) };
}

static START_MESSAGE: OnceLock<u32> = OnceLock::new();

pub(super) fn start_is_pending() -> bool {
    PENDING.with_borrow(Option::is_some)
}

pub(super) fn post_start(key: Key, run: impl FnOnce() + 'static) -> Result<()> {
    if start_is_pending() || target_route(key).is_none() {
        return Ok(());
    }
    // SAFETY: the message name is a static, null-terminated string.
    let message = *START_MESSAGE
        .get_or_init(|| unsafe { RegisterWindowMessageW(w!("Riina::StartPlaylistDrag")) });
    if message == 0 {
        return Err(Error::from_hresult(E_FAIL));
    }
    PENDING.set(Some(PendingStart {
        key,
        run: Box::new(run),
    }));
    // SAFETY: the matching drop registration belongs to this UI thread.
    let posted = unsafe { PostMessageW(Some(key.window()), message, WPARAM(key.token), LPARAM(0)) };
    if posted.is_err() {
        cancel_posted_start(key);
    }
    posted
}

pub(in super::super) fn cancel_posted_start(key: Key) {
    take_start(key);
}

pub(in super::super) fn dispatch_posted_start(key: Key, message: u32, param: WPARAM) -> bool {
    if START_MESSAGE.get() != Some(&message) || param.0 != key.token {
        return false;
    }
    if let Some(start) = take_start(key) {
        // Winit can deliver peer hover events only after its current handler returns.
        (start.run)();
    }
    true
}

fn take_start(key: Key) -> Option<PendingStart> {
    PENDING.with_borrow_mut(|pending| pending.take_if(|entry| entry.key == key))
}

pub(super) struct ModalWake(usize);

impl ModalWake {
    pub(super) fn start() -> Result<Self> {
        // SAFETY: Windows assigns the timer ID and dispatches the callback on this thread.
        let timer = unsafe { SetTimer(None, 0, 25, Some(wake)) };
        if timer == 0 {
            return Err(Error::from_thread());
        }
        Ok(Self(timer))
    }
}

impl Drop for ModalWake {
    fn drop(&mut self) {
        // SAFETY: this guard owns the timer on the thread that created it.
        let _ = unsafe { KillTimer(None, self.0) };
    }
}

unsafe extern "system" fn wake(_: HWND, _: u32, _: usize, _: u32) {
    // A stationary pointer emits no OLE motion. Slint advances its timers
    // and animations when it handles a user event inside the native loop.
    let _ = slint::invoke_from_event_loop(|| {});
}
