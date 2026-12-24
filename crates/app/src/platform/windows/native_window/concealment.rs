//! Keep a player off the screen until it has its opening size.
//!
//! The frame, its controls and the opening media each move or resize a new
//! player. All of that happens behind the curtain.
use super::super::curtain::set_cloaked;
use crate::{NativeVideoHost, PlayerWindow};
use slint::{ComponentHandle, Timer};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

const CHECK: Duration = Duration::from_millis(8);
/// Show a slow opening with its progress rather than nothing at all.
const LIMIT: Duration = Duration::from_millis(800);

#[derive(Clone, Default)]
pub(super) struct Concealment {
    revealed: Rc<Cell<bool>>,
}

impl Concealment {
    /// Cloak a surface that the first rendering pass has created and not yet shown.
    pub(super) fn conceal(&self, window: &slint::Window) {
        if !self.revealed.get() {
            set_cloaked(window, true);
        }
    }

    pub(super) fn reveal(&self, host: &NativeVideoHost, app: &PlayerWindow) {
        if !self.revealed.replace(true) {
            set_cloaked(host.window(), false);
            set_cloaked(app.window(), false);
        }
    }

    /// Reveal the player once the opening media has decided its size and mode.
    pub(super) fn reveal_when_sized(self, host: &NativeVideoHost, app: &PlayerWindow) {
        Opening {
            concealment: self,
            host: host.as_weak(),
            app: app.as_weak(),
            adjusted: app.get_window_size_adjusted_event(),
            started: Instant::now(),
            settled: false,
        }
        .check_later();
    }
}

/// Open media in a player whose windows are still hidden.
pub(crate) fn conceal_until_sized(host: &NativeVideoHost, app: &PlayerWindow) {
    let concealment = Concealment::default();
    concealment.conceal(host.window());
    concealment.conceal(app.window());
    concealment.reveal_when_sized(host, app);
}

struct Opening {
    concealment: Concealment,
    host: slint::Weak<NativeVideoHost>,
    app: slint::Weak<PlayerWindow>,
    adjusted: i32,
    started: Instant,
    settled: bool,
}

impl Opening {
    fn check_later(self) {
        Timer::single_shot(CHECK, move || self.check());
    }

    fn check(mut self) {
        let (Some(host), Some(app)) = (self.host.upgrade(), self.app.upgrade()) else {
            return;
        };
        let decided = self.decided(&app);
        // The controls follow a frame change in the next event.
        if decided && self.settled
            || app.get_fullscreen()
            || app.dialog_state().get_dialog_open()
            || self.started.elapsed() >= LIMIT
        {
            self.concealment.reveal(&host, &app);
            return;
        }
        self.settled = decided;
        self.check_later();
    }

    fn decided(&self, app: &PlayerWindow) -> bool {
        let music = app.music_mode_state();
        if music.get_music_mode() {
            return app.get_loaded();
        }
        let changes_mode = music.get_music_mode_is_audio() && music.get_auto_switch_to_music_mode();
        app.get_window_size_adjusted_event() != self.adjusted && !changes_mode
    }
}
