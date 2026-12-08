//! Edit subtitle preferences while preserving the decoder's accepted state.

use super::read_or_refresh;
use crate::{
    PlayerWindow, PreferencesWindow,
    preferences::model::{PreferenceModel, PreferenceSection},
    preferences_window::live::{
        AssOverrides, SavedSubtitleText, SubtitleText, apply_ass_override,
        apply_subtitle_text_preferences, apply_text_style, restore_ass_override,
        restore_subtitle_text_preferences, restore_text_style,
    },
};
use riina_core::{
    Preferences,
    subtitle_controls::{
        AssOverrideLevel, AutoLoadPreferences, OtherPreferences, PositionPreferences,
        TextStylePreferences,
    },
};
use riina_mpv::CommandSender;

pub(super) struct Draft {
    previous_font: String,
    saved_font: String,
    previous_size: f64,
    previous_live_size: f64,
    previous_style: TextStylePreferences,
    previous_overrides: (i32, i32),
    previous_position: PositionPreferences,
    position: PositionPreferences,
    previous_other: OtherPreferences,
    other: OtherPreferences,
    live_other: OtherPreferences,
    auto_load: AutoLoadPreferences,
}

pub(super) struct Applied {
    pub(super) font: String,
    applied_font: String,
    pub(super) font_size: f64,
    pub(super) style: TextStylePreferences,
    pub(super) primary: AssOverrideLevel,
    pub(super) secondary: AssOverrideLevel,
    selected_overrides: (i32, i32),
}

impl Draft {
    fn saved_text(&self) -> SavedSubtitleText<'_> {
        SavedSubtitleText {
            font: &self.previous_font,
            size: self.previous_size,
            live_size: self.previous_live_size,
        }
    }

    pub(super) fn read(
        app: &PlayerWindow,
        window: &PreferencesWindow,
        model: &PreferenceModel,
        saved: &Preferences,
    ) -> Option<Self> {
        let playback = app.playback_subtitles();
        let previous_size = crate::subtitle_preferences::current_font_size(app);
        let previous_live_size = if playback.get_subtitle_font_size_known() {
            f64::from(playback.get_subtitle_font_size())
        } else {
            previous_size
        };
        let mut previous_other = read_or_refresh(
            crate::subtitle_other_preferences::current_player(app),
            app,
            window,
        )?;
        previous_other.default_encoding = playback.get_subtitle_encoding().to_string();
        let other = read_or_refresh(model.read_section::<OtherPreferences>(window), app, window)?;
        let mut live_other = other.clone();
        // Opening Settings or editing a different field keeps the menu's
        // temporary encoding. Choosing a default applies it to this player.
        if other.default_encoding == saved.subtitle_other.default_encoding
            && !window.subtitle_settings().get_default_encoding_selected()
        {
            live_other
                .default_encoding
                .clone_from(&previous_other.default_encoding);
        }
        Some(Self {
            previous_font: playback.get_subtitle_font().to_string(),
            saved_font: saved.subtitle_font.clone(),
            previous_size,
            previous_live_size,
            previous_style: read_or_refresh(
                crate::subtitle_preferences::current_style(app),
                app,
                window,
            )?,
            previous_overrides: (
                app.player_preferences().get_subtitle_ass_override_index(),
                app.player_preferences()
                    .get_secondary_subtitle_ass_override_index(),
            ),
            previous_position: read_or_refresh(
                crate::subtitle_position_preferences::current_player(app),
                app,
                window,
            )?,
            position: read_or_refresh(
                model.read_section::<PositionPreferences>(window),
                app,
                window,
            )?,
            previous_other,
            other,
            live_other,
            auto_load: read_or_refresh(
                model.read_section::<AutoLoadPreferences>(window),
                app,
                window,
            )?,
        })
    }

    pub(super) fn apply(
        &self,
        app: &PlayerWindow,
        window: &PreferencesWindow,
        sender: &CommandSender,
    ) -> Result<Applied, String> {
        let selected_overrides = (
            window
                .subtitle_settings()
                .get_subtitle_ass_override_primary_index(),
            window
                .subtitle_settings()
                .get_subtitle_ass_override_secondary_index(),
        );
        let selected_font = window.subtitle_settings().get_subtitle_font();
        let font = crate::font_picker::font_name(selected_font)?;
        // An unrelated edit leaves a temporary player font in place.
        let live_font = if font == self.saved_font {
            &self.previous_font
        } else {
            &font
        };
        let size = crate::subtitle_preferences::font_size(
            window
                .subtitle_settings()
                .get_subtitle_font_size_text()
                .as_str(),
        )?;
        let (applied_font, font_size) = apply_subtitle_text_preferences(
            app,
            sender,
            self.saved_text(),
            SubtitleText {
                font: live_font,
                size,
            },
        )?;
        let restore_font = || {
            restore_subtitle_text_preferences(
                app,
                sender,
                self.saved_text(),
                SubtitleText {
                    font: &applied_font,
                    size: font_size,
                },
            );
        };
        let style = crate::subtitle_preferences::current_window_style(window)
            .inspect_err(|_| restore_font())?;
        if let Err(error) = apply_text_style(app, sender, self.previous_style, style) {
            restore_font();
            return Err(error.into());
        }
        let AssOverrides { primary, secondary } =
            match apply_ass_override(app, sender, self.previous_overrides, selected_overrides) {
                Ok(levels) => levels,
                Err(error) => {
                    restore_text_style(app, sender, self.previous_style, style);
                    restore_font();
                    return Err(error.into());
                }
            };
        Ok(Applied {
            font,
            applied_font,
            font_size,
            style,
            primary,
            secondary,
            selected_overrides,
        })
    }

    pub(super) fn apply_tracks(&self, sender: &CommandSender) -> Result<(), String> {
        crate::subtitle_position_preferences::apply(sender, self.previous_position, self.position)?;
        crate::subtitle_other_preferences::apply(sender, &self.previous_other, &self.live_other)
            .inspect_err(|_| self.restore_position(sender))
            .map_err(String::from)
    }

    pub(super) fn project_tracks(
        &self,
        app: &PlayerWindow,
        previous_auto_load: &AutoLoadPreferences,
    ) -> Option<&AutoLoadPreferences> {
        if self.position != self.previous_position {
            self.position.write_player(app);
        }
        crate::subtitle_other_preferences::project_player(
            app,
            &self.other,
            &self.live_other.default_encoding,
        );
        if &self.auto_load == previous_auto_load {
            return None;
        }
        self.auto_load.write_player(app);
        Some(&self.auto_load)
    }

    pub(super) fn put_tracks(&self, preferences: &mut Preferences) {
        self.auto_load.clone().put(preferences);
        self.other.clone().put(preferences);
        self.position.put(preferences);
    }

    pub(super) fn restore_tracks(&self, sender: &CommandSender) {
        if let Err(error) =
            crate::subtitle_other_preferences::apply(sender, &self.live_other, &self.previous_other)
        {
            crate::diagnostics::warn!("Could not restore the previous subtitle settings: {error}");
        }
        self.restore_position(sender);
    }

    fn restore_position(&self, sender: &CommandSender) {
        if let Err(error) = crate::subtitle_position_preferences::apply(
            sender,
            self.position,
            self.previous_position,
        ) {
            crate::diagnostics::warn!("Could not restore the previous subtitle position: {error}");
        }
    }
}

impl Applied {
    pub(super) fn restore(&self, app: &PlayerWindow, sender: &CommandSender, draft: &Draft) {
        restore_text_style(app, sender, draft.previous_style, self.style);
        restore_subtitle_text_preferences(
            app,
            sender,
            draft.saved_text(),
            SubtitleText {
                font: &self.applied_font,
                size: self.font_size,
            },
        );
        restore_ass_override(
            app,
            sender,
            draft.previous_overrides,
            self.selected_overrides,
        );
    }
}
