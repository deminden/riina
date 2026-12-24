//! Subtitle appearance and timing callbacks dispatch portable player intents.
use super::{PlayerContext, bind, delays};
use crate::PlayerWindow;
use riina_core::Command;
use riina_ui::SubtitleColorTarget;

pub(super) fn install(app: &PlayerWindow, context: &PlayerContext) {
    let menu = app.menu_actions();
    let controls = app.control_actions();
    install_appearance(app, context);
    bind!(
        context,
        menu,
        on_set_subtitle_scale_slider,
        command(|value| Command::SubtitleScale(slider_scale(value)))
    );
    bind!(
        context,
        controls,
        on_adjust_subtitle_scale,
        command(|delta| Command::AdjustSubtitleScale(delta.into()))
    );
    bind!(
        context,
        menu,
        on_step_subtitle_scale,
        command(|larger| Command::StepSubtitleScale(larger))
    );
    bind!(
        context,
        controls,
        on_adjust_subtitle_position,
        command(|delta| Command::AdjustSubtitlePosition(delta.into()))
    );
    bind!(
        context,
        menu,
        on_adjust_audio_delay,
        command(|delta| Command::AdjustAudioDelay(delta.into()))
    );
    delays::install_text(app, context);
    bind!(
        context,
        app.sidebar_actions(),
        on_set_subtitle_position,
        command(|secondary, value| if secondary {
            Command::SecondarySubtitlePosition(value.into())
        } else {
            Command::SubtitlePosition(value.into())
        })
    );
    bind!(
        context,
        menu,
        on_adjust_subtitle_delay,
        command(|delta| Command::AdjustSubtitleDelay(delta.into()))
    );
}

/// Each side of the slider advances in 0.05 scale units; the negative side is
/// reciprocal.
fn slider_scale(value: f32) -> f64 {
    let magnitude = ((1.0 + f64::from(value).abs()) * 20.0).round() / 20.0;
    if value < 0.0 {
        magnitude.recip()
    } else {
        magnitude
    }
}

fn install_appearance(app: &PlayerWindow, context: &PlayerContext) {
    crate::platform::subtitle_color_panel::connect_player(app);
    let actions = app.sidebar_actions();
    bind!(
        context,
        actions,
        on_set_subtitle_color,
        upgrade(|ctx, app, target, value| {
            let rgba = [value.red(), value.green(), value.blue(), value.alpha()]
                .map(|channel| f64::from(channel) / 255.0);
            let Ok(color) = riina_core::subtitle_color::SubtitleColor::from_rgba(rgba) else {
                return;
            };
            app.control_actions().invoke_activity();
            let preferences = app.player_preferences();
            match target {
                SubtitleColorTarget::Text => {
                    if ctx.try_send(Command::SubtitleTextColor(color)) {
                        preferences.set_subtitle_text_preference_color(value);
                    }
                }
                SubtitleColorTarget::Shadow => {
                    if ctx.try_send(Command::SubtitleShadowColor(color)) {
                        preferences.set_subtitle_shadow_preference_color(value);
                    }
                }
                SubtitleColorTarget::Outline => {
                    if ctx.try_send(Command::SubtitleBorderColor(color)) {
                        preferences.set_subtitle_outline_preference_color(value);
                    }
                }
            }
        })
    );
    bind!(
        context,
        actions,
        on_set_subtitle_outline_size,
        upgrade(|ctx, app, value| {
            app.control_actions().invoke_activity();
            if ctx.try_send(Command::SubtitleOutlineSize(value.into())) {
                app.player_preferences()
                    .set_subtitle_outline_size_preference(value);
            }
        })
    );
    bind!(
        context,
        actions,
        on_set_subtitle_font_size,
        upgrade(|ctx, app, value| {
            app.control_actions().invoke_activity();
            if ctx.try_send(Command::SubtitleFontSize(value.into())) {
                app.player_preferences()
                    .set_subtitle_font_size_preference(value);
            }
        })
    );
}

pub(super) fn install_encoding(app: &PlayerWindow, context: &PlayerContext) {
    bind!(
        context,
        app.menu_actions(),
        on_set_subtitle_encoding,
        upgrade(|ctx, app, encoding| {
            if !riina_core::subtitle_controls::SUBTITLE_ENCODING_CHOICES
                .iter()
                .any(|(_, code)| *code == encoding.as_str())
            {
                crate::diagnostics::notice(&app, "Unsupported subtitle encoding");
                return;
            }
            app.control_actions().invoke_activity();
            if ctx.try_send(Command::SubtitleEncoding(encoding.to_string())) {
                app.playback_subtitles().set_subtitle_encoding(encoding);
            }
        })
    );
}
