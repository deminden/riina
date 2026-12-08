use super::model::{PreferenceSection, SectionError};
use crate::{PlayerWindow, PreferencesWindow};
use riina_core::{Preferences, thumbnail_preferences::Settings};

impl PreferenceSection for Settings {
    fn get(all: &Preferences) -> Self {
        all.thumbnail_preview.clone()
    }

    fn put(self, all: &mut Preferences) {
        all.thumbnail_preview = self;
    }

    fn read_window(window: &PreferencesWindow) -> Result<Self, SectionError> {
        current_window(window).map_err(SectionError::from)
    }

    fn write_window(&self, window: &PreferencesWindow) {
        install_window(window, self);
    }

    fn write_player(&self, app: &PlayerWindow) {
        install_player(app, self);
    }
}

pub(crate) fn install_player(window: &PlayerWindow, settings: &Settings) {
    let player_preferences = window.player_preferences();
    player_preferences.set_thumbnail_preview_enabled(settings.enabled);
    player_preferences
        .set_thumbnail_cache_size_text(settings.maximum_cache_size_mb.to_string().into());
    player_preferences.set_thumbnail_remote_enabled(settings.enable_for_remote_files);
    player_preferences.set_thumbnail_width_text(settings.width.to_string().into());
    player_preferences.invoke_thumbnail_settings_changed();
}

pub(crate) fn current_player(window: &PlayerWindow) -> Result<Settings, String> {
    let player_preferences = window.player_preferences();
    current(Form {
        enabled: player_preferences.get_thumbnail_preview_enabled(),
        maximum_cache_size_mb: player_preferences.get_thumbnail_cache_size_text().as_str(),
        enable_for_remote_files: player_preferences.get_thumbnail_remote_enabled(),
        width: player_preferences.get_thumbnail_width_text().as_str(),
    })
}

pub(crate) fn install_window(window: &PreferencesWindow, settings: &Settings) {
    window.set_thumbnail_preview_enabled(settings.enabled);
    window.set_thumbnail_cache_size_text(settings.maximum_cache_size_mb.to_string().into());
    window.set_thumbnail_remote_enabled(settings.enable_for_remote_files);
    window.set_thumbnail_width_text(settings.width.to_string().into());
}

pub(crate) fn current_window(window: &PreferencesWindow) -> Result<Settings, String> {
    current(Form {
        enabled: window.get_thumbnail_preview_enabled(),
        maximum_cache_size_mb: window.get_thumbnail_cache_size_text().as_str(),
        enable_for_remote_files: window.get_thumbnail_remote_enabled(),
        width: window.get_thumbnail_width_text().as_str(),
    })
}

/// The thumbnail fields as the player or Settings window holds them.
struct Form<'a> {
    enabled: bool,
    maximum_cache_size_mb: &'a str,
    enable_for_remote_files: bool,
    width: &'a str,
}

fn current(form: Form<'_>) -> Result<Settings, String> {
    let Form {
        enabled,
        maximum_cache_size_mb,
        enable_for_remote_files,
        width,
    } = form;
    let settings = Settings {
        enabled,
        maximum_cache_size_mb: maximum_cache_size_mb
            .parse()
            .map_err(|_| "Thumbnail cache size must be a whole number of megabytes".to_owned())?,
        enable_for_remote_files,
        width: width
            .parse()
            .map_err(|_| "Thumbnail width must be a whole number of points".to_owned())?,
    };
    settings.validate().map_err(|error| error.to_string())?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::{Form, current};
    use riina_core::thumbnail_preferences::Settings;

    #[test]
    fn numeric_settings_parse_as_whole_numbers_and_allow_a_zero_cache_budget() {
        assert_eq!(
            current(Form {
                enabled: true,
                maximum_cache_size_mb: "0",
                enable_for_remote_files: false,
                width: "120"
            })
            .unwrap(),
            Settings {
                maximum_cache_size_mb: 0,
                ..Settings::default()
            }
        );
        assert!(
            current(Form {
                enabled: true,
                maximum_cache_size_mb: "1.5",
                enable_for_remote_files: false,
                width: "120"
            })
            .is_err()
        );
        assert!(
            current(Form {
                enabled: true,
                maximum_cache_size_mb: "500",
                enable_for_remote_files: false,
                width: "2001"
            })
            .is_err()
        );
    }
}
