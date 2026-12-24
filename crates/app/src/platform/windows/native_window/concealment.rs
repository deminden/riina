//! Keep a new player off the screen until it has its opening size.
//!
//! Windows chooses where a window first appears. The frame, its controls and
//! the opening video then each move or resize it. A cloaked window behaves like
//! a visible one everywhere else, so all of that can happen out of sight.
use crate::{NativeVideoHost, PlayerWindow, repeating_timer::RepeatingTimer};
use slint::{ComponentHandle, TimerMode, winit_030::WinitWindowAccessor};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute},
};
use windows::core::BOOL;

const CHECK: Duration = Duration::from_millis(8);
/// Show a slow opening with its progress rather than nothing at all.
const LIMIT: Duration = Duration::from_millis(800);

#[derive(Clone, Default)]
pub(super) struct Concealment(Rc<State>);

#[derive(Default)]
struct State {
    revealed: Cell<bool>,
    timer: RepeatingTimer,
}

impl Concealment {
    /// Cloak a surface that the first rendering pass has created and not yet shown.
    pub(super) fn conceal(&self, window: &slint::Window) {
        if !self.0.revealed.get() {
            set_cloaked(window, true);
        }
    }

    pub(super) fn reveal(&self, host: &NativeVideoHost, app: &PlayerWindow) {
        self.0.timer.stop();
        if !self.0.revealed.replace(true) {
            set_cloaked(host.window(), false);
            set_cloaked(app.window(), false);
        }
    }

    /// Reveal the player once the opening media has decided its size.
    pub(super) fn reveal_when_sized(&self, host: &NativeVideoHost, app: &PlayerWindow) {
        let concealment = Rc::downgrade(&self.0);
        let host = host.as_weak();
        let weak_app = app.as_weak();
        let adjusted = app.get_window_size_adjusted_event();
        let started = Instant::now();
        self.0.timer.start(TimerMode::Repeated, CHECK, move || {
            let (Some(state), Some(host), Some(app)) =
                (concealment.upgrade(), host.upgrade(), weak_app.upgrade())
            else {
                return;
            };
            if app.get_window_size_adjusted_event() != adjusted
                || app.get_fullscreen()
                || app.dialog_state().get_dialog_open()
                || started.elapsed() >= LIMIT
            {
                Self(state).reveal(&host, &app);
            }
        });
    }
}

fn set_cloaked(window: &slint::Window, cloaked: bool) {
    let Some(hwnd) = window
        .with_winit_window(super::super::window_position::hwnd)
        .flatten()
    else {
        return;
    };
    if let Err(error) = cloak(hwnd, cloaked) {
        crate::diagnostics::warn!("Could not change whether the new player is shown: {error}");
    }
}

fn cloak(hwnd: HWND, cloaked: bool) -> windows::core::Result<()> {
    let value = BOOL::from(cloaked);
    // SAFETY: the caller supplies this thread's live window, and DWM copies the BOOL.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            (&raw const value).cast(),
            size_of::<BOOL>() as u32,
        )
    }
}
