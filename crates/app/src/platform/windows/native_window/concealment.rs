//! Keep a new player off the screen until it has its opening size.
//!
//! The frame, its controls and the opening video each move or resize a new
//! player. All of that happens behind the curtain.
use super::super::curtain::set_cloaked;
use crate::{NativeVideoHost, PlayerWindow, repeating_timer::RepeatingTimer};
use slint::{ComponentHandle, TimerMode};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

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

    /// Reveal the player once the opening media has decided its size and mode.
    pub(super) fn reveal_when_sized(&self, host: &NativeVideoHost, app: &PlayerWindow) {
        let concealment = Rc::downgrade(&self.0);
        let host = host.as_weak();
        let weak_app = app.as_weak();
        let adjusted = app.get_window_size_adjusted_event();
        let started = Instant::now();
        let settled = Cell::new(false);
        self.0.timer.start(TimerMode::Repeated, CHECK, move || {
            let (Some(state), Some(host), Some(app)) =
                (concealment.upgrade(), host.upgrade(), weak_app.upgrade())
            else {
                return;
            };
            let music = app.music_mode_state();
            let changes_mode = music.get_music_mode_is_audio()
                && music.get_auto_switch_to_music_mode()
                && !music.get_music_mode();
            let sized = app.get_window_size_adjusted_event() != adjusted && !changes_mode;
            // The controls follow a frame change in the next event.
            if sized && settled.replace(true)
                || app.get_fullscreen()
                || app.dialog_state().get_dialog_open()
                || started.elapsed() >= LIMIT
            {
                Self(state).reveal(&host, &app);
            }
        });
    }
}
