//! Normalize native wheel phases before routing shared playback gestures.
mod seek;

pub(crate) use seek::Gesture as SeekGestures;

use crate::{PlaybackStore, PlayerWindow, platform};
use riina_core::{
    Command,
    control_preferences::{ScrollAction, ScrollEffect, scroll_effect_for_input},
};
use riina_mpv::CommandSender;
use riina_ui::{MusicModeVolumePanel, PlayerControlActions, PlayerCropState, PlayerMusicModeState};
use slint::{
    ComponentHandle,
    winit_030::winit::event::{TouchPhase, WindowEvent},
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

#[derive(Clone, Copy, Default)]
struct ScrollInputState {
    axis: Option<bool>,
    native_delta: Option<(f64, f64)>,
    precise: Option<bool>,
    natural_direction: Option<bool>,
    phase_empty: bool,
    phase_began: bool,
    phase_ended: bool,
    phase_cancelled: bool,
    finger_in_progress: bool,
    momentum: bool,
    momentum_allowed: bool,
    mouse_in_window: bool,
    suppress_current: bool,
    retired_surface_gesture: bool,
    appkit: bool,
}

impl ScrollInputState {
    fn show_music_volume(self, app: &PlayerWindow) {
        let mode = app.global::<PlayerMusicModeState>();
        let current = mode.get_music_mode_volume_panel();
        if !app.get_loaded()
            || !mode.get_music_mode()
            || self.phase_ended
            || self.momentum
            || current == MusicModeVolumePanel::Manual
        {
            return;
        }
        if self.finger_in_progress {
            mode.set_music_mode_volume_panel(MusicModeVolumePanel::Trackpad);
        } else {
            mode.set_music_mode_volume_panel(MusicModeVolumePanel::Wheel);
            mode.set_music_mode_wheel_volume_revision(
                mode.get_music_mode_wheel_volume_revision().wrapping_add(1),
            );
        }
    }
}

fn finish_music_volume_scroll(app: &PlayerWindow) {
    let mode = app.global::<PlayerMusicModeState>();
    if mode.get_music_mode_volume_panel() == MusicModeVolumePanel::Trackpad {
        mode.set_music_mode_volume_panel(MusicModeVolumePanel::Closed);
    }
}

impl ScrollInputState {
    fn record_winit(&mut self, wheel: platform::WinitWheelInput) {
        let platform::WinitWheelInput {
            delta_x,
            delta_y,
            precise,
            phase,
        } = wheel;
        self.appkit = false;
        self.momentum = false;
        self.suppress_current = false;
        self.native_delta = Some((delta_x, delta_y));
        self.precise = Some(precise);
        self.natural_direction = None;
        self.phase_empty = !precise;
        self.phase_began = phase == TouchPhase::Started;
        self.phase_ended = matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled);
        self.phase_cancelled = phase == TouchPhase::Cancelled;
        self.finger_in_progress =
            precise && !self.phase_ended && (self.phase_began || self.finger_in_progress);

        // A wheel event chooses its own axis. A trackpad gesture keeps its
        // first nonzero axis through diagonal movement.
        if !precise || self.phase_began || (!self.phase_ended && self.axis.is_none()) {
            self.axis = first_axis(delta_x, delta_y);
        }
    }

    fn record_appkit(&mut self, event: platform::NativeScrollEvent) {
        self.appkit = true;
        // AppKit's coarse wheel semantics use direction only. Other hosts
        // preserve fractional wheel lines because they lack its precise flag.
        self.native_delta = Some(if event.precise {
            (event.delta_x, event.delta_y)
        } else {
            let unit = |value: f64| if value == 0.0 { 0.0 } else { value.signum() };
            (unit(event.delta_x), unit(event.delta_y))
        });
        self.precise = Some(event.precise);
        self.natural_direction = Some(event.natural_direction);
        self.phase_empty = event.phase_empty;
        self.phase_began = event.phase_began;
        self.phase_ended = event.phase_ended;
        self.phase_cancelled = event.phase_cancelled;
        self.momentum = !event.momentum_phase_empty;
        self.finger_in_progress =
            self.finger() && !self.phase_ended && (self.phase_began || self.finger_in_progress);
        self.suppress_current = self.momentum && !self.momentum_allowed;
        if self.suppress_current {
            return;
        }
        self.momentum_allowed =
            !event.phase_cancelled && (event.phase_ended || self.mouse_in_window);
        if event.phase_empty || event.phase_began || self.axis.is_none() {
            self.axis = first_axis(event.delta_x, event.delta_y);
        }
    }

    fn finger(self) -> bool {
        self.native_delta.is_some() && !self.phase_empty && !self.momentum
    }

    fn discard_retired_surface_events(&mut self) {
        if self.retired_surface_gesture {
            if !self.momentum && (self.phase_began || self.phase_empty) {
                self.retired_surface_gesture = false;
            } else {
                self.suppress_current = true;
            }
        }
    }
}

fn first_axis(delta_x: f64, delta_y: f64) -> Option<bool> {
    (delta_x != 0.0 || delta_y != 0.0).then_some(delta_x != 0.0)
}

pub(super) struct Input {
    app: slint::Weak<PlayerWindow>,
    player: CommandSender,
    playback: PlaybackStore,
    native: Cell<ScrollInputState>,
    appkit: RefCell<VecDeque<platform::NativeScrollEvent>>,
    pub(super) seek: Rc<SeekGestures>,
}

pub(super) fn install(
    app: &PlayerWindow,
    player: &CommandSender,
    playback: PlaybackStore,
) -> (Rc<Input>, platform::PlayerScrollMonitor) {
    let input = Rc::new(Input {
        app: app.as_weak(),
        player: player.clone(),
        playback,
        native: Cell::default(),
        appkit: RefCell::default(),
        seek: Rc::default(),
    });
    let monitor = Rc::downgrade(&input);
    let monitor = platform::PlayerScrollMonitor::install(app, move |event| {
        if let Some(input) = monitor.upgrade() {
            let mut queue = input.appkit.borrow_mut();
            // AppKit may deliver nested events before Winit drains its queue.
            if queue.len() == 64 {
                queue.pop_front();
            }
            queue.push_back(event);
        }
    });
    let callback = input.clone();
    app.global::<PlayerControlActions>()
        .on_scroll_action_request(move |x, y| callback.route(x, y, None));
    let callback = input.clone();
    app.global::<PlayerControlActions>()
        .on_seek_scroll_action_request(move |x, y| callback.route(x, y, Some(ScrollAction::Seek)));
    let callback = input.clone();
    app.global::<PlayerControlActions>()
        .on_volume_scroll_action_request(move |x, y| {
            callback.route(x, y, Some(ScrollAction::Volume))
        });
    let callback = Rc::downgrade(&input);
    app.global::<PlayerControlActions>()
        .on_cancel_scroll_gesture(move || {
            if let Some(input) = callback.upgrade() {
                input.retire_scroll_surface();
            }
        });
    (input, monitor)
}

impl Input {
    fn retire_scroll_surface(&self) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        let last = self.native.get();
        let retiring = last.retired_surface_gesture || last.finger_in_progress;
        self.native.set(ScrollInputState {
            mouse_in_window: last.mouse_in_window,
            // A native finger gesture can continue delivering events after
            // the compact controls replace the main surface in the same window.
            retired_surface_gesture: retiring,
            suppress_current: retiring || last.momentum,
            ..ScrollInputState::default()
        });
        self.seek.finish(
            &app,
            &self.player,
            &self.playback,
            seek::End::SurfaceChanged,
        );
        finish_music_volume_scroll(&app);
    }

    pub(super) fn window_event(&self, window: &slint::Window, event: &WindowEvent) -> bool {
        let Some(app) = self.app.upgrade() else {
            return false;
        };
        let mut input = self.native.get();
        match event {
            WindowEvent::CursorEntered { .. } => input.mouse_in_window = true,
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => {
                input.mouse_in_window = false;
                input.momentum_allowed = false;
                input.axis = None;
                input.finger_in_progress = false;
                finish_music_volume_scroll(&app);
                let reason = if matches!(event, WindowEvent::Focused(false)) {
                    seek::End::FocusLost
                } else {
                    seek::End::Interrupted
                };
                self.seek.finish(&app, &self.player, &self.playback, reason);
                if matches!(event, WindowEvent::Focused(false))
                    && self
                        .seek
                        .finish_pointer(&app, &self.player, &self.playback, reason)
                {
                    app.invoke_cancel_timeline_tracking();
                }
            }
            WindowEvent::Focused(true) => {
                self.seek.focus_returned(&app, &self.player, &self.playback)
            }
            _ => {}
        }
        let suppressed = if let Some(wheel) = platform::winit_wheel_input(window, event) {
            if app.global::<PlayerCropState>().get_crop_editing() {
                self.appkit.borrow_mut().clear();
                self.native.set(ScrollInputState {
                    mouse_in_window: input.mouse_in_window,
                    ..ScrollInputState::default()
                });
                return true;
            }
            if let Some(event) = matching_appkit(&mut self.appkit.borrow_mut(), &wheel) {
                input.record_appkit(event);
            } else {
                input.record_winit(wheel);
            }
            input.discard_retired_surface_events();
            self.wheel_boundary(&app, input);
            input.suppress_current || self.seek.pointer_active()
        } else {
            false
        };
        self.native.set(input);
        suppressed
    }

    fn wheel_boundary(&self, app: &PlayerWindow, input: ScrollInputState) {
        if input.suppress_current || input.momentum {
            return;
        }
        if input.phase_ended && input.finger() {
            let reason = if input.phase_cancelled {
                seek::End::Interrupted
            } else {
                seek::End::Completed
            };
            self.seek.finish(app, &self.player, &self.playback, reason);
            finish_music_volume_scroll(app);
        } else if input.phase_began || input.phase_empty {
            self.seek
                .finish(app, &self.player, &self.playback, seek::End::Interrupted);
            finish_music_volume_scroll(app);
        }
        if input.phase_began && input.finger() {
            self.seek.begin();
        } else if input.phase_empty {
            self.seek.mouse_wheel();
        }
    }

    fn route(&self, delta_x: f32, delta_y: f32, override_action: Option<ScrollAction>) -> bool {
        let Some(app) = self.app.upgrade() else {
            return false;
        };
        if app.get_scroll_input_suppressed()
            || app.global::<PlayerCropState>().get_crop_editing()
            || self.seek.pointer_active()
        {
            return true;
        }
        let input = self.native.get();
        if input.phase_cancelled || input.suppress_current {
            return true;
        }
        let horizontal = if input.appkit {
            input.axis.unwrap_or(false)
        } else {
            input.axis.unwrap_or_else(|| delta_x.abs() > delta_y.abs())
        };
        let precise = input
            .precise
            .unwrap_or_else(|| delta_x.abs().max(delta_y.abs()) < 60.0);
        let (mut delta_x, mut delta_y) = input.native_delta.unwrap_or_else(|| {
            let divisor = if precise { 1.0 } else { 60.0 };
            (f64::from(delta_x) / divisor, f64::from(delta_y) / divisor)
        });
        if input.appkit {
            if input.natural_direction == Some(true) {
                delta_y = -delta_y;
            } else {
                delta_x = -delta_x;
            }
        }
        let delta = if horizontal { delta_x } else { delta_y };
        let Ok(settings) = crate::control_preferences::current_player(&app) else {
            return false;
        };
        let action = override_action.unwrap_or(if horizontal {
            settings.horizontal_scroll_action
        } else {
            settings.vertical_scroll_action
        });
        // Some hosts send a zero-delta start. A slider already defines the
        // route, while the video surface may need the first nonzero axis.
        let route_known = input.axis.is_some()
            || override_action.is_some()
            || settings.horizontal_scroll_action == settings.vertical_scroll_action;
        if input.finger() && route_known {
            self.seek.claim(
                &app,
                &self.player,
                &self.playback,
                action == ScrollAction::Seek,
            );
        }
        let effect = scroll_effect_for_input(
            &settings,
            action,
            horizontal,
            delta,
            precise,
            input.phase_empty,
        );
        let show_music_volume = override_action.is_none() && action == ScrollAction::Volume;
        // A routed finger start can reveal the volume before the first delta.
        if show_music_volume && route_known && input.finger_in_progress && delta == 0.0 {
            input.show_music_volume(&app);
            return true;
        }
        let command = match effect {
            ScrollEffect::None => return false,
            ScrollEffect::AdjustVolume(delta) => Command::AdjustVolume {
                delta,
                boost: app
                    .global::<riina_ui::PlayerPreferences>()
                    .get_volume_boost(),
            },
            ScrollEffect::Seek(seconds) => Command::SeekWithType {
                seconds,
                seek_type: settings.seek_type,
            },
            ScrollEffect::AdjustSpeed(fraction) => Command::ScrollSpeed(fraction),
        };
        app.global::<PlayerControlActions>().invoke_activity();
        if matches!(command, Command::SeekWithType { .. }) {
            let source = if input.momentum || input.finger() && input.phase_ended {
                seek::Input::Momentum
            } else if input.finger() {
                seek::Input::Finger
            } else {
                seek::Input::Wheel
            };
            self.seek
                .seek(&app, &self.player, &self.playback, source, command);
        } else if let Err(error) = self.player.send(command) {
            crate::diagnostics::report(&app, error);
        } else if show_music_volume {
            input.show_music_volume(&app);
        }
        true
    }
}

fn matching_appkit(
    queue: &mut VecDeque<platform::NativeScrollEvent>,
    wheel: &platform::WinitWheelInput,
) -> Option<platform::NativeScrollEvent> {
    let matches_delta = |native: f64, winit: f64| {
        if wheel.precise {
            (native - winit).abs() < 0.001
        } else {
            f64::from(native as f32) == winit
        }
    };
    let index = queue.iter().position(|event| {
        event.precise == wheel.precise
            && event.winit_phase == wheel.phase
            && matches_delta(event.delta_x, wheel.delta_x)
            && matches_delta(event.delta_y, wheel.delta_y)
    })?;
    // Native child views can consume a wheel event without passing it to Winit.
    queue.drain(..=index).next_back()
}

#[cfg(test)]
mod tests;
