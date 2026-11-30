//! Volume controls and output device selection.
use crate::PlayerWindow;
use riina_core::Command;
use riina_mpv::CommandSender;
use riina_ui::PlayerMenuActions;
use slint::ComponentHandle;

pub(super) fn install_volume(app: &PlayerWindow, command_sender: &CommandSender) {
    let boost_player = command_sender.clone();
    let weak = app.as_weak();
    app.global::<riina_ui::PlayerSidebarActions>()
        .on_set_volume_boost(move |enabled| {
            if let Some(app) = weak.upgrade() {
                let volume = app
                    .global::<riina_ui::PlaybackAudioState>()
                    .get_volume()
                    .min(if enabled { 200.0 } else { 100.0 });
                match boost_player.send(Command::SetVolumeBoost(enabled)) {
                    Ok(()) => {
                        app.global::<riina_ui::PlayerPreferences>()
                            .set_volume_boost(enabled);
                        app.global::<riina_ui::PlaybackAudioState>()
                            .set_volume(volume);
                    }
                    Err(error) => crate::diagnostics::report(&app, error),
                }
                app.global::<riina_ui::PlayerControlActions>()
                    .invoke_activity();
            }
        });
    let volume_player = command_sender.clone();
    let weak = app.as_weak();
    app.global::<riina_ui::PlayerControlActions>()
        .on_set_volume(move |volume| {
            let Some(app) = weak.upgrade() else { return };
            app.global::<riina_ui::PlayerControlActions>()
                .invoke_activity();
            let limit = if app
                .global::<riina_ui::PlayerPreferences>()
                .get_volume_boost()
            {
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
    let weak = app.as_weak();
    app.global::<PlayerMenuActions>()
        .on_adjust_volume(move |delta| {
            let Some(app) = weak.upgrade() else { return };
            app.global::<riina_ui::PlayerControlActions>()
                .invoke_activity();
            if let Err(error) = adjustment_player.send(Command::AdjustVolume {
                delta: delta as f64,
                boost: app
                    .global::<riina_ui::PlayerPreferences>()
                    .get_volume_boost(),
            }) {
                crate::diagnostics::report(&app, error);
            }
        });
}

pub(super) fn install_audio_device(
    app: &PlayerWindow,
    player: &CommandSender,
    playback: &crate::PlaybackStore,
) {
    let audio_device_player = player.clone();
    let audio_device_state = playback.clone();
    let audio_device_app = app.as_weak();
    app.global::<PlayerMenuActions>()
        .on_set_audio_device(move |device| {
            let Some(app) = audio_device_app.upgrade() else {
                return;
            };
            let device = device.to_string();
            let available = riina_core::sync::lock(&audio_device_state)
                .audio_devices
                .iter()
                .any(|available| available.name == device);
            if !available {
                app.set_status("That audio device is no longer available".into());
                return;
            }
            app.global::<riina_ui::PlayerControlActions>()
                .invoke_activity();
            if let Err(error) = audio_device_player.send(Command::AudioDevice(device)) {
                crate::diagnostics::report(&app, error);
            }
        });
}
