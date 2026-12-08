//! Keep OSD fields parsed as one draft before any visible or saved state changes.
use super::model::{FieldReason, PreferenceSection, SectionError};
use super::section_fields::FieldGlobal;
use crate::{PlayerWindow, PreferencesWindow};
use riina_core::Preferences;

preference_fields! {
    /// OSD switches with the same name in the profile, the Settings window and
    /// the player.
    pub(crate) struct Flags {
        enable_osd: bool => get_osd_enabled, set_osd_enabled;
        disable_osd_file_start: bool => get_disable_osd_file_start, set_disable_osd_file_start;
        disable_osd_pause_resume: bool =>
            get_disable_osd_pause_resume,
            set_disable_osd_pause_resume;
        disable_osd_speed: bool => get_disable_osd_speed, set_disable_osd_speed;
        disable_osd_seek: bool => get_disable_osd_seek, set_disable_osd_seek;
        display_time_and_battery_in_fullscreen: bool =>
            get_display_time_and_battery_in_fullscreen,
            set_display_time_and_battery_in_fullscreen;
    }
    globals: PreferencesWindow, riina_ui::PlayerPreferences<'_>
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Settings {
    pub flags: Flags,
    pub timeout_secs: f64,
    pub text_size: f64,
}

impl PreferenceSection for Settings {
    fn get(all: &Preferences) -> Self {
        Self {
            flags: Flags::from_profile(all),
            timeout_secs: all.osd_timeout_secs,
            text_size: all.osd_text_size,
        }
    }

    fn put(self, all: &mut Preferences) {
        self.flags.put(all);
        all.osd_timeout_secs = self.timeout_secs;
        all.osd_text_size = self.text_size;
    }

    fn read_window(window: &PreferencesWindow) -> Result<Self, SectionError> {
        current_preferences(window)
    }

    fn write_window(&self, window: &PreferencesWindow) {
        self.install_preferences(window);
    }

    fn write_player(&self, app: &PlayerWindow) {
        self.install_player(app);
    }
}

pub(crate) fn current_player(window: &PlayerWindow) -> Settings {
    let player_preferences = window.player_preferences();
    Settings {
        flags: player_preferences.read_fields(),
        timeout_secs: f64::from(player_preferences.get_osd_timeout_secs()),
        text_size: f64::from(player_preferences.get_osd_text_size()),
    }
}

pub(crate) fn current_preferences(window: &PreferencesWindow) -> Result<Settings, SectionError> {
    let settings = Settings {
        flags: window.read_fields(),
        timeout_secs: parse(&window.get_osd_timeout_text(), "OSD auto-hide time")?,
        text_size: parse(&window.get_osd_text_size_text(), "OSD text size")?,
    };
    settings.validate()?;
    Ok(settings)
}

impl Settings {
    pub(crate) fn validate(self) -> Result<Self, SectionError> {
        std::time::Duration::try_from_secs_f64(self.timeout_secs)
            .map_err(|_| "Enter a finite OSD auto-hide time")?;
        if !self.text_size.is_finite() || !(5.0..=500.0).contains(&self.text_size) {
            return Err("OSD text size must be between 5 and 500 points".into());
        }
        Ok(self)
    }

    pub(crate) fn install_player(self, window: &PlayerWindow) {
        let player_preferences = window.player_preferences();
        player_preferences.write_fields(&self.flags);
        player_preferences.set_osd_timeout_secs(self.timeout_secs as f32);
        player_preferences.set_osd_text_size(self.text_size as f32);
    }

    pub(crate) fn install_preferences(self, window: &PreferencesWindow) {
        window.write_fields(&self.flags);
        window.set_osd_timeout_text(format_number(self.timeout_secs).into());
        window.set_osd_text_size_text(format_number(self.text_size).into());
    }
}

fn parse(text: &str, name: &'static str) -> Result<f64, SectionError> {
    text.trim()
        .parse::<f64>()
        .map_err(|_| SectionError::field(name, FieldReason::NotNumeric))
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::{Flags, Settings, format_number, parse};

    const FLAGS: Flags = Flags {
        enable_osd: true,
        disable_osd_file_start: false,
        disable_osd_pause_resume: false,
        disable_osd_speed: false,
        disable_osd_seek: false,
        display_time_and_battery_in_fullscreen: false,
    };

    #[test]
    fn numeric_drafts_preserve_source_defaults_and_reject_invalid_text() {
        assert_eq!(parse(" 1 ", "timeout").unwrap(), 1.0);
        assert_eq!(parse("20.5", "size").unwrap(), 20.5);
        assert_eq!(format_number(20.0), "20");
        for input in ["", "NaN", "infinity", "-1"] {
            let parsed = parse(input, "size");
            if let Ok(value) = parsed {
                assert!(
                    Settings {
                        flags: FLAGS,
                        timeout_secs: 1.0,
                        text_size: value,
                    }
                    .validate()
                    .is_err()
                );
            } else {
                assert!(parsed.is_err());
            }
        }
        for invalid in [0.0, 4.99, 500.01, f64::NAN, f64::INFINITY] {
            assert!(
                Settings {
                    flags: FLAGS,
                    timeout_secs: 1.0,
                    text_size: invalid,
                }
                .validate()
                .is_err()
            );
        }
    }
}
