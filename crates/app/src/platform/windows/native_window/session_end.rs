//! Finish playback before Windows ends the process with the user's session.
//!
//! Signing out, restarting and an installer that closes running applications
//! all send this message, and none of them lets the event loop return.
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, WM_ENDSESSION, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
    },
    core::w,
};

type Finish = Box<dyn Fn()>;

/// A hidden top-level window, because message-only windows are not told.
pub(super) struct SessionEnd {
    hwnd: HWND,
    // The subclass reads this until the window is gone.
    _finish: Box<Finish>,
}

impl SessionEnd {
    pub(super) fn watch(finish: impl Fn() + 'static) -> windows::core::Result<Self> {
        let finish: Box<Finish> = Box::new(Box::new(finish));
        // SAFETY: STATIC is a predefined class, and this thread owns the window.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Riina session"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )
        }?;
        let watcher = Self {
            hwnd,
            _finish: finish,
        };
        let reference = (&raw const *watcher._finish) as usize;
        // SAFETY: the box outlives the window, which this thread destroys first.
        if !unsafe { SetWindowSubclass(hwnd, Some(session_proc), 1, reference) }.as_bool() {
            return Err(windows::core::Error::from_thread());
        }
        Ok(watcher)
    }
}

impl Drop for SessionEnd {
    fn drop(&mut self) {
        // SAFETY: this thread created the window. Destroying it ends the subclass.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

unsafe extern "system" fn session_proc(
    hwnd: HWND,
    message: u32,
    ending: WPARAM,
    reason: LPARAM,
    _id: usize,
    finish: usize,
) -> LRESULT {
    if message == WM_ENDSESSION && ending.0 != 0 {
        // SAFETY: SessionEnd keeps the callback until this window is destroyed.
        let finish = unsafe { &*(finish as *const Finish) };
        finish();
        return LRESULT(0);
    }
    // SAFETY: every other message continues down the window's own chain.
    unsafe { DefSubclassProc(hwnd, message, ending, reason) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_QUERYENDSESSION};

    #[test]
    fn only_a_confirmed_session_end_finishes_playback() {
        let finished = Rc::new(Cell::new(0));
        let count = finished.clone();
        let watcher = SessionEnd::watch(move || count.set(count.get() + 1)).unwrap();
        let send = |message, ending| {
            // SAFETY: the test owns this live window and both messages carry values.
            unsafe { SendMessageW(watcher.hwnd, message, Some(WPARAM(ending)), None) }
        };
        assert_eq!(send(WM_QUERYENDSESSION, 0), LRESULT(1));
        send(WM_ENDSESSION, 0);
        assert_eq!(finished.get(), 0, "Another application can refuse");
        send(WM_ENDSESSION, 1);
        assert_eq!(finished.get(), 1);
    }
}
