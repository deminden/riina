//! Route audio and subtitle delay editors through typed, lane-specific commands.
use crate::{DelayLane, PlayerWindow};
use riina_core::Command;
use riina_mpv::CommandSender;
use riina_ui::QuickSettingsEdit;
use slint::ComponentHandle;

pub(super) fn install_sliders(app: &PlayerWindow, player: &CommandSender) {
    let delay_player = player.clone();
    app.global::<riina_ui::PlayerSidebarActions>()
        .on_format_delay_preview(|value| {
            crate::localized_number::format_delay(value.into()).into()
        });
    let weak = app.as_weak();
    app.global::<riina_ui::PlayerSidebarActions>()
        .on_set_delay(move |lane, value| {
            if let Some(app) = weak.upgrade() {
                app.global::<riina_ui::PlayerControlActions>()
                    .invoke_activity();
                if let Err(error) = delay_player.send(delay_command(lane, f64::from(value))) {
                    crate::diagnostics::report(&app, error);
                }
            }
        });
}

pub(super) fn install_text(app: &PlayerWindow, player: &CommandSender) {
    let text_delay_player = player.clone();
    let weak = app.as_weak();
    app.global::<riina_ui::PlayerSidebarActions>()
        .on_set_delay_text(move |lane, text| {
            let Some(app) = weak.upgrade() else {
                return QuickSettingsEdit::default();
            };
            app.global::<riina_ui::PlayerControlActions>()
                .invoke_activity();
            let result = crate::localized_number::normalize_delay_entry(&text)
                .map_err(str::to_owned)
                .and_then(|normalized| {
                    riina_core::timing_controls::parse_delay_seconds(&normalized)
                        .map_err(|error| error.to_string())
                })
                .and_then(|delay| {
                    text_delay_player
                        .send(delay_command(lane, delay))
                        .map(|()| delay)
                        .map_err(String::from)
                });
            match result {
                Ok(delay) => QuickSettingsEdit {
                    accepted: true,
                    display_text: crate::localized_number::format_delay(delay).into(),
                },
                Err(error) => {
                    app.set_status(error.into());
                    QuickSettingsEdit::default()
                }
            }
        });
}

fn delay_command(lane: DelayLane, value: f64) -> Command {
    match lane {
        DelayLane::Audio => Command::AudioDelay(value),
        DelayLane::PrimarySubtitle => Command::SubtitleDelay(value),
        DelayLane::SecondarySubtitle => Command::SecondarySubtitleDelay(value),
    }
}
