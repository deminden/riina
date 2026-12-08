//! Volume controls and output device selection.
use crate::PlayerWindow;
use crate::ui_binding::bind;
use riina_core::Command;
use riina_mpv::CommandSender;
use slint::ComponentHandle;

pub(super) fn install_volume(app: &PlayerWindow, command_sender: &CommandSender) {
    let boost_player = command_sender.clone();
    bind!(
        window(app),
        app.sidebar_actions(),
        on_set_volume_boost,
        [],
        |app, enabled| {
            let volume = app
                .playback_audio()
                .get_volume()
                .min(if enabled { 200.0 } else { 100.0 });
            match boost_player.send(Command::SetVolumeBoost(enabled)) {
                Ok(()) => {
                    app.player_preferences().set_volume_boost(enabled);
                    app.playback_audio().set_volume(volume);
                }
                Err(error) => crate::diagnostics::report(&app, error),
            }
            app.control_actions().invoke_activity();
        }
    );
    let volume_player = command_sender.clone();
    let weak = app.as_weak();
    app.control_actions().on_set_volume(move |volume| {
        let Some(app) = weak.upgrade() else { return };
        app.control_actions().invoke_activity();
        let limit = if app.player_preferences().get_volume_boost() {
            200.0
        } else {
            100.0
        };
        if let Err(error) = volume_player.send(Command::Volume((volume as f64).min(limit)))
            && let Some(app) = weak.upgrade()
        {
            crate::diagnostics::report(&app, error);
        }
    });
}

pub(super) fn install_volume_adjustment(app: &PlayerWindow, command_sender: &CommandSender) {
    let adjustment_player = command_sender.clone();
    bind!(
        window(app),
        app.menu_actions(),
        on_adjust_volume,
        [],
        |app, delta| {
            app.control_actions().invoke_activity();
            if let Err(error) = adjustment_player.send(Command::AdjustVolume {
                delta: delta as f64,
                boost: app.player_preferences().get_volume_boost(),
            }) {
                crate::diagnostics::report(&app, error);
            }
        }
    );
}

pub(super) fn install_audio_device(
    app: &PlayerWindow,
    player: &CommandSender,
    playback: &crate::PlaybackStore,
) {
    let audio_device_player = player.clone();
    let audio_device_state = playback.clone();
    bind!(
        window(app),
        app.menu_actions(),
        on_set_audio_device,
        [],
        |app, device| {
            let device = device.to_string();
            let available = riina_core::sync::lock(&audio_device_state)
                .audio_devices
                .iter()
                .any(|available| available.name == device);
            if !available {
                crate::diagnostics::notice(&app, "That audio device is no longer available");
                return;
            }
            app.control_actions().invoke_activity();
            if let Err(error) = audio_device_player.send(Command::AudioDevice(device)) {
                crate::diagnostics::report(&app, error);
            }
        }
    );
}
