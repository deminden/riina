//! Resolve clicks within the native double-click interval in the owning player.
use crate::ui_binding::bind;
use crate::{NativeVideoHost, PlaybackStore, PlayerWindow, player_ui::media_scope::MediaScope};
use riina_core::{
    Command,
    control_preferences::{DeferredClicks, MouseAction, MouseEffect},
    sync::lock,
};
use riina_mpv::CommandSender;
use slint::{
    ComponentHandle, Timer, TimerMode, Weak,
    winit_030::{WinitWindowAccessor, winit::event::WindowEvent},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

pub(super) struct ClickState {
    window: slint::Weak<PlayerWindow>,
    player: CommandSender,
    playback: PlaybackStore,
    clicks: RefCell<DeferredClicks<Timer>>,
}

impl ClickState {
    pub(super) fn observe(&self, event: &WindowEvent) {
        if matches!(
            event,
            WindowEvent::CursorEntered { .. } | WindowEvent::CursorLeft { .. }
        ) {
            self.clicks.borrow_mut().crossed_pointer_boundary();
        }
    }

    fn single(self: &Rc<Self>, index: i32) {
        let Some(app) = self.window.upgrade() else {
            return;
        };
        let Some(action) = action_from_index(&app, index) else {
            return;
        };
        if app.player_preferences().get_control_double_click_index() == MouseAction::None.index() {
            perform(&app, &self.player, action, None);
            return;
        }

        let media = self.media_scope(&app);
        let state = Rc::downgrade(self);
        let mut clicks = self.clicks.borrow_mut();
        let (id, timer) = clicks.schedule(action, Timer::default());
        timer.start(
            TimerMode::SingleShot,
            riina_ui::double_click_interval(app.window()),
            move || {
                if let Some(state) = state.upgrade() {
                    let action = state.clicks.borrow_mut().expire(id);
                    if let Some(action) = action {
                        state.perform_for_media(action, media);
                    }
                }
            },
        );
    }

    fn double(self: &Rc<Self>, index: i32) {
        self.clicks.borrow_mut().cancel_latest();
        let Some(app) = self.window.upgrade() else {
            return;
        };
        let Some(action) = action_from_index(&app, index) else {
            return;
        };
        let media = self.media_scope(&app);
        let state = Rc::downgrade(self);
        // Fullscreen may move the native surface issuing this pointer release.
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(state) = state.upgrade() {
                state.perform_for_media(action, media);
            }
        });
    }

    fn media_scope(&self, app: &PlayerWindow) -> MediaScope {
        MediaScope::current(app, &lock(&self.playback))
    }

    fn perform_for_media(&self, action: MouseAction, media: MediaScope) {
        // A new open request can arrive before libmpv replaces the old file.
        if let Some(app) = self.window.upgrade()
            && self.media_scope(&app) == media
        {
            perform(&app, &self.player, action, Some(media.generation));
        }
    }

    fn send(&self, index: i32) {
        if let Some(app) = self.window.upgrade() {
            dispatch(&app, &self.player, index);
        }
    }
}

pub(super) fn install(
    app: &PlayerWindow,
    player: &CommandSender,
    playback: PlaybackStore,
) -> Rc<ClickState> {
    let state = Rc::new(ClickState {
        window: app.as_weak(),
        player: player.clone(),
        playback,
        clicks: RefCell::default(),
    });
    let actions = app.control_actions();
    let single = state.clone();
    actions.on_single_click_action(move |index| single.single(index));
    let double = state.clone();
    actions.on_double_click_action(move |index| double.double(index));
    let button = state.clone();
    actions.on_mouse_button_action(move |index| button.send(index));
    state
}

pub(super) fn install_window_drag(app: &PlayerWindow, native_host: Option<Weak<NativeVideoHost>>) {
    bind!(
        window(app),
        app.control_actions(),
        on_drag_player_window,
        [],
        |app| {
            let host = native_host.as_ref().and_then(Weak::upgrade);
            if native_host.is_some() && host.is_none() {
                return;
            }
            // The Windows controls surface follows its separate video frame.
            let window = host
                .as_ref()
                .map_or_else(|| app.window(), ComponentHandle::window);
            if let Some(Err(error)) = window.with_winit_window(|native| native.drag_window()) {
                crate::diagnostics::warn!("Could not drag the player window: {error}");
            }
        }
    );
}

pub(super) fn dispatch(app: &PlayerWindow, player: &CommandSender, index: i32) {
    if let Some(action) = action_from_index(app, index) {
        perform(app, player, action, None);
    }
}

fn action_from_index(app: &PlayerWindow, index: i32) -> Option<MouseAction> {
    let action = MouseAction::from_index(index);
    if action.is_none() {
        crate::diagnostics::notice(app, "Invalid mouse action preference");
    }
    action
}

fn perform(
    app: &PlayerWindow,
    player: &CommandSender,
    action: MouseAction,
    media_generation: Option<u64>,
) {
    if app.crop_state().get_crop_editing() || app.dialog_state().get_dialog_open() {
        return;
    }
    let effect = action.effect(app.get_paused());
    let command = match effect {
        MouseEffect::None => return,
        MouseEffect::Fullscreen => {
            app.menu_actions().invoke_toggle_fullscreen();
            return;
        }
        MouseEffect::SetPaused(paused) => {
            if !app.get_loaded() {
                return;
            }
            Command::SetPaused(paused)
        }
        MouseEffect::HideControls => {
            if app.player_preferences().get_control_auto_hide_enabled() {
                app.controls_state().set_controls_visible(false);
            }
            return;
        }
        MouseEffect::PictureInPicture => {
            app.menu_actions().invoke_toggle_picture_in_picture();
            return;
        }
        MouseEffect::CycleAbLoop => {
            if !app.get_loaded() {
                return;
            }
            Command::CycleAbLoop
        }
        MouseEffect::ResetSpeed => {
            if !app.get_loaded() {
                return;
            }
            Command::Speed(1.0)
        }
    };
    let result = match media_generation {
        Some(generation) => player.send_for_media(generation, command),
        None => player.send(command),
    };
    if let Err(error) = result {
        crate::diagnostics::report(app, error);
    }
}

#[cfg(test)]
mod tests;
