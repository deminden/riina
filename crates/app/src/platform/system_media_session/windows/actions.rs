//! Dispatch shell requests through the active input profile on the UI thread.
use super::{CommandSender, PlaybackStore, PlayerWindow};
use ::windows::Media::SystemMediaTransportControlsButton as Button;
use riina_core::{Command, LoopMode, playlist::Direction, sync::lock};
use riina_ui::PlayerPreferences;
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
    Rate(f64),
    Repeat(LoopMode),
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
            Transport, dispatch_system_media_key, seek_remote_media, send_remote_command,
            set_remote_speed, step_remote_playlist, system_skip_intervals_for_profile,
        };
        match self {
            Self::Position(seconds) if lock(latest).seekable => {
                seek_remote_media(app, sender, generation, seconds, true);
            }
            Self::Rate(speed) => set_remote_speed(app, sender, generation, speed),
            Self::Repeat(mode) => {
                send_remote_command(app, sender, generation, Command::SetLoopMode(mode));
            }
            Self::Button(Button::Play) => Transport::Play.apply(app),
            Self::Button(Button::Pause) => Transport::Pause.apply(app),
            Self::Button(Button::Stop) => Transport::Stop.apply(app),
            Self::Button(button @ (Button::Next | Button::Previous)) => {
                let direction = if button == Button::Next {
                    Direction::Next
                } else {
                    Direction::Previous
                };
                step_remote_playlist(app, sender, generation, direction);
            }
            Self::Button(button @ (Button::FastForward | Button::Rewind)) => {
                let forward = button == Button::FastForward;
                let key = if forward { "FORWARD" } else { "REWIND" };
                if dispatch_system_media_key(app, key) {
                    return;
                }
                let profile = app
                    .global::<PlayerPreferences>()
                    .get_key_binding_current_profile();
                let (forward_interval, backward_interval) =
                    system_skip_intervals_for_profile(profile.as_str());
                let seconds = if forward {
                    forward_interval.unwrap_or(15.0)
                } else {
                    -backward_interval.unwrap_or(15.0)
                };
                if lock(latest).seekable {
                    seek_remote_media(app, sender, generation, seconds, false);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_shell_rate_and_repeat_requests_use_typed_player_commands() {
        i_slint_backend_testing::init_no_event_loop();
        let player = PlayerWindow::new().unwrap();
        let playback = PlaybackStore::default();
        let (sender, engine) = CommandSender::recording(4);
        for action in [
            Action::Rate(1.234_567_8),
            Action::Rate(f64::NAN),
            Action::Rate(0.0),
            Action::Repeat(LoopMode::Playlist),
        ] {
            action.apply(&player, &playback, &sender, 7);
        }
        assert_eq!(engine.commands.try_recv(), Ok(Command::Speed(1.234_568)));
        assert_eq!(
            engine.commands.try_recv(),
            Ok(Command::SetLoopMode(LoopMode::Playlist))
        );
        assert!(engine.commands.try_recv().is_err());
    }
}
