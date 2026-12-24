//! Volume controls and output device selection.
use super::{PlayerContext, bind};
use crate::PlayerWindow;
use riina_core::Command;

fn volume_limit(boost: bool) -> f32 {
    if boost { 200.0 } else { 100.0 }
}

pub(super) fn install(app: &PlayerWindow, context: &PlayerContext) {
    bind!(
        context,
        app.sidebar_actions(),
        on_set_volume_boost,
        upgrade(|ctx, app, enabled| {
            let audio = app.playback_audio();
            let volume = audio.get_volume().min(volume_limit(enabled));
            if ctx.try_send(Command::SetVolumeBoost(enabled)) {
                app.player_preferences().set_volume_boost(enabled);
                audio.set_volume(volume);
            }
            ctx.activity();
        })
    );
    bind!(
        context,
        app.control_actions(),
        on_set_volume,
        upgrade(|ctx, app, volume| {
            ctx.activity();
            let limit = volume_limit(app.player_preferences().get_volume_boost());
            ctx.send(Command::Volume(volume.min(limit).into()));
        })
    );
    bind!(
        context,
        app.menu_actions(),
        on_adjust_volume,
        upgrade(|ctx, app, delta| {
            ctx.activity();
            ctx.send(Command::AdjustVolume {
                delta: delta.into(),
                boost: app.player_preferences().get_volume_boost(),
            });
        })
    );
}

pub(super) fn install_audio_device(app: &PlayerWindow, context: &PlayerContext) {
    bind!(
        context,
        app.menu_actions(),
        on_set_audio_device,
        upgrade(|ctx, app, device| {
            let available = riina_core::sync::lock(ctx.playback())
                .audio_devices
                .iter()
                .any(|available| available.name == device.as_str());
            if !available {
                crate::diagnostics::notice(&app, "That audio device is no longer available");
                return;
            }
            ctx.activity();
            ctx.send(Command::AudioDevice(device.to_string()));
        })
    );
}
