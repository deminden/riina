//! Resolve clicks within the native double-click interval in the owning player.
use crate::PlayerWindow;
use riina_core::{
    Command,
    control_preferences::{MouseAction, MouseEffect},
};
use riina_mpv::CommandSender;
use riina_ui::{PlayerControlActions, PlayerControlsState, PlayerMenuActions, PlayerPreferences};
use slint::{ComponentHandle, Timer, TimerMode, winit_030::winit::event::WindowEvent};
use std::{cell::Cell, rc::Rc, time::Duration};

#[derive(Clone, Copy)]
struct DeferredClick {
    index: i32,
    boundary_crossings: u8,
}

#[derive(Default)]
pub(super) struct ClickState {
    pending: Cell<Option<DeferredClick>>,
    timer: Timer,
}

impl ClickState {
    pub(super) fn observe(&self, event: &WindowEvent) {
        if matches!(
            event,
            WindowEvent::CursorEntered { .. } | WindowEvent::CursorLeft { .. }
        ) && let Some(mut pending) = self.pending.get()
        {
            pending.boundary_crossings = pending.boundary_crossings.saturating_add(1);
            self.pending.set(Some(pending));
        }
    }

    fn expire(&self, app: &PlayerWindow, player: &CommandSender) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        // Leaving and returning revealed the controls again after this click.
        if pending.index != MouseAction::HideOsc.index() || pending.boundary_crossings < 2 {
            dispatch(app, player, pending.index);
        }
    }
}

pub(super) fn install(app: &PlayerWindow, player: &CommandSender) -> Rc<ClickState> {
    let clicks = Rc::new(ClickState::default());
    let actions = app.global::<PlayerControlActions>();
    let single = clicks.clone();
    let single_player = player.clone();
    let single_app = app.as_weak();
    actions.on_single_click_action(move |index| {
        let Some(app) = single_app.upgrade() else {
            return;
        };
        if app
            .global::<PlayerPreferences>()
            .get_control_double_click_index()
            == MouseAction::None.index()
        {
            dispatch(&app, &single_player, index);
            return;
        }
        single.pending.set(Some(DeferredClick {
            index,
            boundary_crossings: 0,
        }));
        let state = Rc::downgrade(&single);
        let player = single_player.clone();
        let weak = single_app.clone();
        single.timer.start(
            TimerMode::SingleShot,
            riina_ui::double_click_interval(app.window()),
            move || {
                if let (Some(state), Some(app)) = (state.upgrade(), weak.upgrade()) {
                    state.expire(&app, &player);
                }
            },
        );
    });

    let double = clicks.clone();
    let double_player = player.clone();
    let double_app = app.as_weak();
    actions.on_double_click_action(move |index| {
        double.timer.stop();
        double.pending.set(None);
        let app = double_app.clone();
        let player = double_player.clone();
        // Fullscreen may move the native surface issuing this pointer release.
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(app) = app.upgrade() {
                dispatch(&app, &player, index);
            }
        });
    });

    let button_player = player.clone();
    let button_app = app.as_weak();
    actions.on_mouse_button_action(move |index| {
        if let Some(app) = button_app.upgrade() {
            dispatch(&app, &button_player, index);
        }
    });
    clicks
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
