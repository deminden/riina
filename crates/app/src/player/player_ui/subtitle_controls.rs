//! Subtitle appearance and timing callbacks dispatch portable player intents.
use crate::PlayerWindow;
use crate::ui_binding::bind;
use riina_core::Command;
use riina_mpv::CommandSender;
use riina_ui::SubtitleColorTarget;
use slint::ComponentHandle;

pub(super) fn install(app: &PlayerWindow, player: &CommandSender) {
    let menu = app.menu_actions();
    let scale_player = player.clone();
    install_appearance(app, player);
    bind!(
        window(app),
        menu,
        on_set_subtitle_scale_slider,
        [player],
        |app, value| {
            app.control_actions().invoke_activity();
            // Each side advances in 0.05 scale units; the negative side is reciprocal.
            let magnitude = ((1.0 + f64::from(value).abs()) * 20.0).round() / 20.0;
            let scale = if value < 0.0 {
                magnitude.recip()
            } else {
                magnitude
            };
            if let Err(error) = player.send(Command::SubtitleScale(scale)) {
                crate::diagnostics::report(&app, error);
            }
        }
    );
    let weak = app.as_weak();
    app.control_actions()
        .on_adjust_subtitle_scale(move |delta| {
            if let Some(app) = weak.upgrade() {
                app.control_actions().invoke_activity();
            }
            if let Err(error) = scale_player.send(Command::AdjustSubtitleScale(delta as f64))
                && let Some(app) = weak.upgrade()
            {
                crate::diagnostics::report(&app, error);
            }
        });
    let multiply_scale_player = player.clone();
    let weak = app.as_weak();
    menu.on_multiply_subtitle_scale(move |factor| {
        if let Some(app) = weak.upgrade() {
            app.control_actions().invoke_activity();
        }
        if let Err(error) =
            multiply_scale_player.send(Command::MultiplySubtitleScale(factor as f64))
            && let Some(app) = weak.upgrade()
        {
            crate::diagnostics::report(&app, error);
        }
    });
    let position_player = player.clone();
    let weak = app.as_weak();
    app.control_actions()
        .on_adjust_subtitle_position(move |delta| {
            if let Some(app) = weak.upgrade() {
                app.control_actions().invoke_activity();
            }
            if let Err(error) = position_player.send(Command::AdjustSubtitlePosition(delta as f64))
                && let Some(app) = weak.upgrade()
            {
                crate::diagnostics::report(&app, error);
            }
        });
    let audio_delay_player = player.clone();
    let weak = app.as_weak();
    menu.on_adjust_audio_delay(move |delta| {
        if let Some(app) = weak.upgrade() {
            app.control_actions().invoke_activity();
        }
        if let Err(error) = audio_delay_player.send(Command::AdjustAudioDelay(delta as f64))
            && let Some(app) = weak.upgrade()
        {
            crate::diagnostics::report(&app, error);
        }
    });
    let delay_player = player.clone();
    super::delays::install_text(app, player);
    bind!(
        window(app),
        app.sidebar_actions(),
        on_set_subtitle_position,
        [player],
        |app, secondary, value| {
            app.control_actions().invoke_activity();
            if let Err(error) = player.send(if secondary {
                Command::SecondarySubtitlePosition(value as f64)
            } else {
                Command::SubtitlePosition(value as f64)
            }) {
                crate::diagnostics::report(&app, error);
            }
        }
    );
    let weak = app.as_weak();
    menu.on_adjust_subtitle_delay(move |delta| {
        if let Some(app) = weak.upgrade() {
            app.control_actions().invoke_activity();
        }
        if let Err(error) = delay_player.send(Command::AdjustSubtitleDelay(delta as f64))
            && let Some(app) = weak.upgrade()
        {
            crate::diagnostics::report(&app, error);
        }
    });
}

fn install_appearance(app: &PlayerWindow, player: &CommandSender) {
    crate::platform::subtitle_color_panel::connect_player(app);
    bind!(
        window(app),
        app.sidebar_actions(),
        on_set_subtitle_color,
        [player],
        |app, target, value| {
            let rgba = [value.red(), value.green(), value.blue(), value.alpha()]
                .map(|channel| f64::from(channel) / 255.0);
            let Ok(color) = riina_core::subtitle_color::SubtitleColor::from_rgba(rgba) else {
                return;
            };
            let command = match target {
                SubtitleColorTarget::Text => Command::SubtitleTextColor(color),
                SubtitleColorTarget::Shadow => Command::SubtitleShadowColor(color),
                SubtitleColorTarget::Outline => Command::SubtitleBorderColor(color),
            };
            app.control_actions().invoke_activity();
            if let Err(error) = player.send(command) {
                crate::diagnostics::report(&app, error);
            } else {
                let preferences = app.player_preferences();
                match target {
                    SubtitleColorTarget::Text => {
                        preferences.set_subtitle_text_preference_color(value)
                    }
                    SubtitleColorTarget::Shadow => {
                        preferences.set_subtitle_shadow_preference_color(value);
                    }
                    SubtitleColorTarget::Outline => {
                        preferences.set_subtitle_outline_preference_color(value)
                    }
                }
            }
        }
    );
    bind!(
        window(app),
        app.sidebar_actions(),
        on_set_subtitle_outline_size,
        [player],
        |app, value| {
            app.control_actions().invoke_activity();
            if let Err(error) = player.send(Command::SubtitleOutlineSize(value as f64)) {
                crate::diagnostics::report(&app, error);
            } else {
                app.player_preferences()
                    .set_subtitle_outline_size_preference(value);
            }
        }
    );
    bind!(
        window(app),
        app.sidebar_actions(),
        on_set_subtitle_font_size,
        [player],
        |app, value| {
            app.control_actions().invoke_activity();
            if let Err(error) = player.send(Command::SubtitleFontSize(value as f64)) {
                crate::diagnostics::report(&app, error);
            } else {
                app.player_preferences()
                    .set_subtitle_font_size_preference(value);
            }
        }
    );
}

pub(super) fn install_encoding(app: &PlayerWindow, player: &CommandSender) {
    bind!(
        window(app),
        app.menu_actions(),
        on_set_subtitle_encoding,
        [player],
        |app, encoding| {
            let encoding = encoding.to_string();
            if !riina_core::subtitle_controls::SUBTITLE_ENCODING_CHOICES
                .iter()
                .any(|(_, code)| *code == encoding.as_str())
            {
                crate::diagnostics::notice(&app, "Unsupported subtitle encoding");
                return;
            }
            app.control_actions().invoke_activity();
            match player.send(Command::SubtitleEncoding(encoding.clone())) {
                Ok(()) => app
                    .playback_subtitles()
                    .set_subtitle_encoding(encoding.into()),
                Err(error) => crate::diagnostics::report(&app, error),
            }
        }
    );
}
