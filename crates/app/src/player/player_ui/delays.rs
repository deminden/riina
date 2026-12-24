//! Route audio and subtitle delay editors through typed, lane-specific commands.
use super::{PlayerContext, bind};
use crate::{DelayLane, PlayerWindow};
use riina_core::Command;
use riina_ui::QuickSettingsEdit;

pub(super) fn install_sliders(app: &PlayerWindow, context: &PlayerContext) {
    let actions = app.sidebar_actions();
    actions.on_format_delay_preview(|value| {
        crate::localized_number::format_delay(value.into()).into()
    });
    bind!(
        context,
        actions,
        on_set_delay,
        command(|lane, value| delay_command(lane, value.into()))
    );
}

pub(super) fn install_text(app: &PlayerWindow, context: &PlayerContext) {
    bind!(
        context,
        app.sidebar_actions(),
        on_set_delay_text,
        |ctx, lane, text| {
            ctx.activity();
            let result = crate::localized_number::normalize_delay_entry(&text)
                .map_err(str::to_owned)
                .and_then(|normalized| {
                    riina_core::timing_controls::parse_delay_seconds(&normalized)
                        .map_err(|error| error.to_string())
                })
                .and_then(|delay| {
                    ctx.commands()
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
                    if let Some(app) = ctx.app() {
                        crate::diagnostics::notice(&app, error);
                    }
                    QuickSettingsEdit::default()
                }
            }
        }
    );
}

fn delay_command(lane: DelayLane, value: f64) -> Command {
    match lane {
        DelayLane::Audio => Command::AudioDelay(value),
        DelayLane::PrimarySubtitle => Command::SubtitleDelay(value),
        DelayLane::SecondarySubtitle => Command::SecondarySubtitleDelay(value),
    }
}
