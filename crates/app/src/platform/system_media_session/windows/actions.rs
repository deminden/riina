//! Dispatch shell requests through the active input profile on the UI thread.
use super::{CommandSender, PlaybackStore, PlayerWindow};
use ::windows::Media::SystemMediaTransportControlsButton as Button;
use riina_core::{playlist::Direction, sync::lock};
use riina_ui::{PlayerControlActions, PlayerMenuActions, PlayerPreferences};
use slint::{ComponentHandle, Weak};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

#[derive(Clone)]
pub(super) struct Destination {
    app: Weak<PlayerWindow>,
    latest: PlaybackStore,
    sender: CommandSender,
    enabled: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
}

impl Destination {
    pub(super) fn new(
        app: Weak<PlayerWindow>,
        latest: PlaybackStore,
        sender: CommandSender,
        enabled: Arc<AtomicBool>,
        generation: Arc<AtomicU64>,
    ) -> Self {
        Self {
            app,
            latest,
            sender,
            enabled,
            generation,
        }
    }

    pub(super) fn post(&self, action: Action) {
        if !self.enabled.load(Ordering::Acquire) {
            return;
        }
        let pending = self.clone();
        let generation = self.generation.load(Ordering::Acquire);
        let _ = slint::invoke_from_event_loop(move || {
            if pending.enabled.load(Ordering::Acquire)
                && let Some(app) = pending.app.upgrade()
                && app.get_loaded()
                && app
                    .global::<PlayerPreferences>()
                    .get_key_binding_use_system_media_controls()
                && lock(&pending.latest).generation == generation
            {
                action.apply(&app, &pending.latest, &pending.sender, generation);
            }
        });
    }
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    Button(Button),
    Position(f64),
}

impl Action {
    fn apply(
        self,
        app: &PlayerWindow,
        latest: &PlaybackStore,
        sender: &CommandSender,
        generation: u64,
    ) {
        use super::super::key_actions::{
            dispatch_system_media_key, seek_remote_media, step_remote_playlist,
            system_skip_intervals_for_profile,
        };
        let controls = app.global::<PlayerControlActions>();
        let menu = app.global::<PlayerMenuActions>();
        let Action::Button(button) = self else {
            if let Action::Position(seconds) = self
                && lock(latest).seekable
            {
                seek_remote_media(app, sender, generation, seconds, true);
            }
            return;
        };
        let key = match button {
            Button::Play => "PLAYONLY",
            Button::Pause => "PAUSEONLY",
            Button::Stop => "STOP",
            Button::Next | Button::Previous => {
                let direction = if button == Button::Next {
                    Direction::Next
                } else {
                    Direction::Previous
                };
                step_remote_playlist(app, sender, generation, direction);
                return;
            }
            Button::FastForward => "FORWARD",
            Button::Rewind => "REWIND",
            _ => return,
        };
        if dispatch_system_media_key(app, key) {
            return;
        }
        match button {
            Button::Play => controls.invoke_set_paused(false),
            Button::Pause => controls.invoke_set_paused(true),
            Button::Stop => menu.invoke_stop(),
            Button::FastForward | Button::Rewind => {
                let profile = app
                    .global::<PlayerPreferences>()
                    .get_key_binding_current_profile();
                let (forward, backward) = system_skip_intervals_for_profile(profile.as_str());
                let seconds = if button == Button::FastForward {
                    forward.unwrap_or(15.0)
                } else {
                    -backward.unwrap_or(15.0)
                };
                if lock(latest).seekable {
                    seek_remote_media(app, sender, generation, seconds, false);
                }
            }
            _ => {}
        }
    }
}
