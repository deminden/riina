//! Resolve clicks within the native double-click interval in the owning player.
use crate::PlayerWindow;
use riina_core::{
    Command,
    control_preferences::{MouseAction, MouseEffect},
};
use riina_mpv::CommandSender;
use riina_ui::{PlayerControlActions, PlayerControlsState, PlayerMenuActions, PlayerPreferences};
use slint::{ComponentHandle, Timer, TimerMode, winit_030::winit::event::WindowEvent};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

struct DeferredClick {
    index: i32,
    boundary_crossings: Cell<u8>,
    timer: Timer,
}

pub(super) struct ClickState {
    window: slint::Weak<PlayerWindow>,
    player: CommandSender,
    pending: RefCell<Vec<Rc<DeferredClick>>>,
    latest: RefCell<Weak<DeferredClick>>,
}

impl ClickState {
    pub(super) fn observe(&self, event: &WindowEvent) {
        if matches!(
            event,
            WindowEvent::CursorEntered { .. } | WindowEvent::CursorLeft { .. }
        ) {
            for click in self.pending.borrow().iter() {
                click
                    .boundary_crossings
                    .set(click.boundary_crossings.get().saturating_add(1));
            }
        }
    }

    fn single(self: &Rc<Self>, index: i32) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        if app
            .global::<PlayerPreferences>()
            .get_control_double_click_index()
            == MouseAction::None.index()
        {
            dispatch(&app, &self.player, index);
            return;
        }
        let click = Rc::new(DeferredClick {
            index,
            boundary_crossings: Cell::new(0),
            timer: Timer::default(),
        });
        let state = Rc::downgrade(self);
        let pending = Rc::downgrade(&click);
        self.pending.borrow_mut().push(click.clone());
        self.latest.replace(pending.clone());
        click.timer.start(
            TimerMode::SingleShot,
            riina_ui::double_click_interval(app.window()),
            move || {
                if let (Some(state), Some(pending)) = (state.upgrade(), pending.upgrade()) {
                    state.expire(&pending);
                }
            },
        );
    }

    fn expire(&self, click: &Rc<DeferredClick>) {
        self.remove(click);
        // Leaving and returning revealed the controls again after this click.
        if click.index != MouseAction::HideOsc.index() || click.boundary_crossings.get() < 2 {
            self.send(click.index);
        }
    }

    fn remove(&self, click: &Rc<DeferredClick>) {
        self.pending
            .borrow_mut()
            .retain(|scheduled| !Rc::ptr_eq(scheduled, click));
    }

    fn double(self: &Rc<Self>, index: i32) {
        // A double-click supersedes only the most recent deferred single. A
        // separate click may still be waiting for its own interval to end.
        if let Some(click) = self.latest.take().upgrade() {
            self.remove(&click);
        }
        let state = Rc::downgrade(self);
        // Fullscreen may move the native surface issuing this pointer release.
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(state) = state.upgrade() {
                state.send(index);
            }
        });
    }

    fn send(&self, index: i32) {
        if let Some(app) = self.window.upgrade() {
            dispatch(&app, &self.player, index);
        }
    }
}

pub(super) fn install(app: &PlayerWindow, player: &CommandSender) -> Rc<ClickState> {
    let state = Rc::new(ClickState {
        window: app.as_weak(),
        player: player.clone(),
        pending: RefCell::default(),
        latest: RefCell::default(),
    });
    let actions = app.global::<PlayerControlActions>();
    let single = state.clone();
    actions.on_single_click_action(move |index| single.single(index));
    let double = state.clone();
    actions.on_double_click_action(move |index| double.double(index));
    let button = state.clone();
    actions.on_mouse_button_action(move |index| button.send(index));
    state
}

pub(super) fn dispatch(app: &PlayerWindow, player: &CommandSender, index: i32) {
    let Some(action) = MouseAction::from_index(index) else {
        app.set_status("Invalid mouse action preference".into());
        return;
    };
    if app.global::<riina_ui::PlayerCropState>().get_crop_editing()
        || app
            .global::<riina_ui::PlayerDialogState>()
            .get_dialog_open()
    {
        return;
    }
    let effect = action.effect(app.get_paused());
    let result = match effect {
        MouseEffect::None => return,
        MouseEffect::Fullscreen => {
            app.global::<PlayerMenuActions>().invoke_toggle_fullscreen();
            return;
        }
        MouseEffect::SetPaused(paused) => {
            if !app.get_loaded() {
                return;
            }
            player.set_paused(paused)
        }
        MouseEffect::HideControls => {
            if app
                .global::<PlayerPreferences>()
                .get_control_auto_hide_enabled()
            {
                app.global::<PlayerControlsState>()
                    .set_controls_visible(false);
            }
            return;
        }
        MouseEffect::PictureInPicture => {
            app.global::<PlayerMenuActions>()
                .invoke_toggle_picture_in_picture();
            return;
        }
        MouseEffect::CycleAbLoop => {
            if !app.get_loaded() {
                return;
            }
            player.send(Command::CycleAbLoop)
        }
        MouseEffect::ResetSpeed => {
            if !app.get_loaded() {
                return;
            }
            player.send(Command::Speed(1.0))
        }
    };
    if let Err(error) = result {
        crate::diagnostics::report(app, error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::winit_030::winit::event::DeviceId;

    #[test]
    fn unrelated_single_clicks_keep_their_own_deadlines() -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        app.set_loaded(true);
        app.set_paused(true);
        let (sender, received) = CommandSender::recording(4);
        install(&app, &sender);
        app.global::<PlayerPreferences>()
            .set_control_double_click_index(MouseAction::Fullscreen.index());
        let clicks = app.global::<PlayerControlActions>();
        let delay = riina_ui::double_click_interval(app.window());
        let advance = |duration| {
            i_slint_backend_testing::mock_elapsed_time(duration);
            slint::platform::update_timers_and_animations();
        };

        clicks.invoke_single_click_action(MouseAction::Pause.index());
        advance(delay / 2);
        clicks.invoke_single_click_action(MouseAction::ResetSpeed.index());
        advance(delay / 2 + Duration::from_millis(1));
        assert_eq!(received.commands.try_recv(), Ok(Command::SetPaused(false)));
        assert_eq!(
            received.commands.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        );
        advance(delay / 2);
        assert_eq!(received.commands.try_recv(), Ok(Command::Speed(1.0)));

        clicks.invoke_single_click_action(MouseAction::Pause.index());
        advance(delay / 2);
        clicks.invoke_single_click_action(MouseAction::ResetSpeed.index());
        clicks.invoke_double_click_action(MouseAction::None.index());
        advance(delay);
        assert_eq!(received.commands.try_recv(), Ok(Command::SetPaused(false)));
        assert_eq!(
            received.commands.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        );
        Ok(())
    }

    #[test]
    fn reentering_the_player_cancels_only_a_pending_hide() {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        app.set_loaded(true);
        app.set_paused(true);
        let (sender, received) = CommandSender::recording(4);
        let state = install(&app, &sender);
        app.global::<PlayerPreferences>()
            .set_control_double_click_index(MouseAction::Fullscreen.index());
        let controls = app.global::<PlayerControlsState>();
        let clicks = app.global::<PlayerControlActions>();
        let left = WindowEvent::CursorLeft {
            device_id: DeviceId::dummy(),
        };
        let entered = WindowEvent::CursorEntered {
            device_id: DeviceId::dummy(),
        };
        let advance = || {
            i_slint_backend_testing::mock_elapsed_time(
                riina_ui::double_click_interval(app.window()) + Duration::from_millis(1),
            );
            slint::platform::update_timers_and_animations();
        };

        controls.set_controls_visible(true);
        clicks.invoke_single_click_action(MouseAction::HideOsc.index());
        state.observe(&left);
        state.observe(&entered);
        advance();
        assert!(controls.get_controls_visible());

        clicks.invoke_single_click_action(MouseAction::HideOsc.index());
        state.observe(&left);
        advance();
        assert!(!controls.get_controls_visible());

        clicks.invoke_single_click_action(MouseAction::Pause.index());
        state.observe(&left);
        state.observe(&entered);
        advance();
        assert_eq!(
            received.commands.try_recv(),
            Ok(Command::SetPaused(false)),
            "re-entry should preserve a deferred playback action"
        );

        let fullscreen = Rc::new(Cell::new(0));
        let entered_fullscreen = fullscreen.clone();
        app.global::<PlayerMenuActions>()
            .on_toggle_fullscreen(move || entered_fullscreen.set(entered_fullscreen.get() + 1));
        controls.set_controls_visible(true);
        clicks.invoke_single_click_action(MouseAction::HideOsc.index());
        clicks.invoke_double_click_action(MouseAction::Fullscreen.index());
        advance();
        assert_eq!(fullscreen.get(), 1);
        assert!(controls.get_controls_visible());
    }
}
