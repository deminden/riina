//! Advanced mpv options stay opt-in and are applied before the next engine starts.
use super::model::{PreferenceSection, SectionError};
use crate::{AdvancedMpvOptionRow, PreferencesWindow};
use riina_core::Preferences;
use riina_core::advanced_preferences::{LogLevel, MpvOption, Settings};
use slint::{ComponentHandle, Model, VecModel};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

impl PreferenceSection for Settings {
    fn get(all: &Preferences) -> Self {
        all.advanced.clone()
    }

    fn put(self, all: &mut Preferences) {
        all.advanced = self;
    }

    fn read_window(window: &PreferencesWindow) -> Result<Self, SectionError> {
        current_window(window).map_err(SectionError::from)
    }

    fn write_window(&self, window: &PreferencesWindow) {
        install_window(window, self);
    }

    fn needs_restart(&self, previous: &Self) -> bool {
        self != previous
    }
}

pub(crate) fn install_window(window: &PreferencesWindow, settings: &Settings) {
    window
        .global::<crate::AdvancedSettingsState>()
        .set_advanced_enabled(settings.enabled);
    window
        .global::<crate::AdvancedSettingsState>()
        .set_advanced_log_level_index(log_level_index(settings.log_level));
    window
        .global::<crate::AdvancedSettingsState>()
        .set_advanced_logging_enabled(settings.logging_enabled);
    window
        .global::<crate::AdvancedSettingsState>()
        .set_advanced_use_mpv_osd(settings.use_mpv_osd);
    window
        .global::<crate::AdvancedSettingsState>()
        .set_advanced_use_config_directory(settings.use_config_directory);
    window
        .global::<crate::AdvancedSettingsState>()
        .set_advanced_config_directory_text(settings.config_directory.clone().into());
    let options = Rc::new(VecModel::from(
        settings
            .user_options
            .iter()
            .map(|option| AdvancedMpvOptionRow {
                name: option.name.as_str().into(),
                value: option.value.as_str().into(),
            })
            .collect::<Vec<_>>(),
    ));
    let state = window.global::<crate::AdvancedSettingsState>();
    state.set_advanced_mpv_options(options.clone().into());

    let weak = window.as_weak();
    let shared = options.clone();
    window.on_advanced_option_added(move || {
        let Some(window) = weak.upgrade() else { return };
        if shared.row_count() >= 256 {
            return;
        }
        shared.push(AdvancedMpvOptionRow {
            name: "name".into(),
            value: "value".into(),
        });
        window
            .global::<crate::AdvancedSettingsState>()
            .set_advanced_mpv_option_selection(shared.row_count() as i32 - 1);
        window.invoke_settings_changed();
    });
    let weak = window.as_weak();
    let shared = options.clone();
    window.on_advanced_option_removed(move |index| {
        let Some(window) = weak.upgrade() else { return };
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        if index >= shared.row_count() {
            return;
        }
        shared.remove(index);
        let selection = (index as i32).min(shared.row_count() as i32 - 1);
        window
            .global::<crate::AdvancedSettingsState>()
            .set_advanced_mpv_option_selection(selection);
        window.invoke_settings_changed();
    });
    let weak = window.as_weak();
    let shared = options.clone();
    window.on_advanced_option_edited(move |index, name, value| {
        let (Some(window), Ok(index)) = (weak.upgrade(), usize::try_from(index)) else {
            return;
        };
        replace_option(
            &window,
            &shared,
            index,
            AdvancedMpvOptionRow { name, value },
        );
    });
    let weak = window.as_weak();
    let shared = options.clone();
    state.on_paste_option_key(move |index| {
        let (Some(window), Ok(index)) = (weak.upgrade(), usize::try_from(index)) else {
            return false;
        };
        let Some(text) = crate::platform::text_edit::clipboard_text(window.window()) else {
            return false;
        };
        let handled = split_pasted_option(&text)
            .is_some_and(|row| replace_option(&window, &shared, index, row));
        if handled {
            let state = window.global::<crate::AdvancedSettingsState>();
            state.set_key_paste_revision(state.get_key_paste_revision().wrapping_add(1));
        }
        handled
    });
    let weak = window.as_weak();
    window.on_advanced_option_moved(move |index, slot| {
        let (Some(window), Ok(index), Ok(slot)) = (
            weak.upgrade(),
            usize::try_from(index),
            usize::try_from(slot),
        ) else {
            return;
        };
        let state = window.global::<crate::AdvancedSettingsState>();
        if !state.get_advanced_enabled() {
            return;
        }
        let count = options.row_count();
        if index >= count || slot > count || slot == index || slot == index + 1 {
            return;
        }
        let destination = slot - usize::from(index < slot);
        let mut rows = options.iter().collect::<Vec<_>>();
        let option = rows.remove(index);
        rows.insert(destination, option);
        options.set_vec(rows);
        state.set_advanced_mpv_option_selection(destination as i32);
        window.invoke_settings_changed();
    });
}

fn replace_option(
    window: &PreferencesWindow,
    options: &VecModel<AdvancedMpvOptionRow>,
    index: usize,
    option: AdvancedMpvOptionRow,
) -> bool {
    let Some(previous) = options.row_data(index) else {
        return false;
    };
    if previous != option {
        options.set_row_data(index, option);
        window.invoke_settings_changed();
    }
    true
}

fn split_pasted_option(text: &str) -> Option<AdvancedMpvOptionRow> {
    let (name, value) = text.split_once('=')?;
    let (name, value) = (name.trim(), value.trim());
    (!name.is_empty() && !value.is_empty()).then(|| AdvancedMpvOptionRow {
        name: name.into(),
        value: value.into(),
    })
}

pub(crate) fn connect_actions(
    window: &PreferencesWindow,
    preferences_path: &Path,
    open_log_viewer: impl Fn() + 'static,
    report: impl Fn(String) + 'static,
) {
    let log_directory = preferences_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    window.on_advanced_open_log_folder(move || {
        if let Err(error) = crate::platform::open_directory(&log_directory) {
            report(format!("Could not open the log directory: {error}"));
        }
    });
    window.on_advanced_open_log_viewer(open_log_viewer);
}

pub(crate) fn current_window(window: &PreferencesWindow) -> Result<Settings, String> {
    let log_level = log_level_from_index(
        window
            .global::<crate::AdvancedSettingsState>()
            .get_advanced_log_level_index(),
    )
    .ok_or("Choose a valid log level")?;
    let model = window
        .global::<crate::AdvancedSettingsState>()
        .get_advanced_mpv_options();
    let user_options = (0..model.row_count())
        .filter_map(|index| model.row_data(index))
        .map(|row| MpvOption {
            name: row.name.to_string(),
            value: row.value.to_string(),
        })
        .collect();
    let settings = Settings {
        enabled: window
            .global::<crate::AdvancedSettingsState>()
            .get_advanced_enabled(),
        logging_enabled: window
            .global::<crate::AdvancedSettingsState>()
            .get_advanced_logging_enabled(),
        log_level,
        use_mpv_osd: window
            .global::<crate::AdvancedSettingsState>()
            .get_advanced_use_mpv_osd(),
        use_config_directory: window
            .global::<crate::AdvancedSettingsState>()
            .get_advanced_use_config_directory(),
        config_directory: window
            .global::<crate::AdvancedSettingsState>()
            .get_advanced_config_directory_text()
            .to_string(),
        user_options,
    };
    settings.validate()?;
    Ok(settings)
}

pub(crate) fn engine_options(
    settings: &Settings,
    preferences_path: &Path,
) -> Result<Vec<(String, String)>, String> {
    settings.validate()?;
    let mut options = vec![(
        "osd-level".into(),
        if settings.enabled && settings.use_mpv_osd {
            "1"
        } else {
            "0"
        }
        .into(),
    )];
    if !settings.enabled {
        return Ok(options);
    }
    if settings.logging_enabled {
        let log_path = preferences_path.with_file_name("native-player.log");
        options.push(("log-file".into(), log_path.to_string_lossy().into_owned()));
        options.push((
            "msg-level".into(),
            mpv_message_level(settings.log_level).into(),
        ));
    }
    if settings.use_config_directory {
        let directory = resolve_directory(&settings.config_directory)?;
        options.push(("config".into(), "yes".into()));
        options.push(("config-dir".into(), directory));
    }
    options.extend(
        settings
            .user_options
            .iter()
            .map(|option| (option.name.clone(), option.value.clone())),
    );
    Ok(options)
}

fn resolve_directory(value: &str) -> Result<String, String> {
    let home = dirs::home_dir().ok_or("The home directory is unavailable")?;
    let path = if value == "~" {
        home
    } else if let Some(rest) = value
        .strip_prefix("~/")
        .or_else(|| value.strip_prefix("~\\"))
    {
        home.join(rest)
    } else {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            path
        } else {
            std::env::current_dir()
                .map_err(|error| error.to_string())?
                .join(path)
        }
    };
    Ok(path.to_string_lossy().into_owned())
}

fn log_level_index(level: LogLevel) -> i32 {
    match level {
        LogLevel::Verbose => 0,
        LogLevel::Debug => 1,
        LogLevel::Warning => 2,
        LogLevel::Error => 3,
    }
}

fn log_level_from_index(index: i32) -> Option<LogLevel> {
    match index {
        0 => Some(LogLevel::Verbose),
        1 => Some(LogLevel::Debug),
        2 => Some(LogLevel::Warning),
        3 => Some(LogLevel::Error),
        _ => None,
    }
}

fn mpv_message_level(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Verbose => "all=v",
        LogLevel::Debug => "all=debug",
        LogLevel::Warning => "all=warn",
        LogLevel::Error => "all=error",
    }
}

#[cfg(test)]
mod editor_tests;

#[cfg(test)]
mod tests {
    use super::{engine_options, resolve_directory, split_pasted_option};
    use riina_core::advanced_preferences::{LogLevel, MpvOption, Settings};
    use std::path::{Path, PathBuf};

    #[test]
    fn relative_mpv_config_directories_become_absolute() {
        let resolved = resolve_directory("profile/mpv").unwrap();
        assert!(PathBuf::from(resolved).is_absolute());
    }

    #[test]
    fn pasted_key_value_pairs_fill_both_editor_fields_without_dropping_equals_in_value() {
        let row = split_pasted_option("  screenshot-template = frame=%n ").unwrap();
        assert_eq!(row.name, "screenshot-template");
        assert_eq!(row.value, "frame=%n");
        assert!(split_pasted_option("incomplete=").is_none());
        assert!(split_pasted_option("=other").is_none());
        assert!(split_pasted_option("literal").is_none());
    }

    #[test]
    fn engine_defaults_keep_the_internal_osd_off_and_advanced_options_opt_in() {
        assert_eq!(
            engine_options(&Settings::default(), Path::new("settings.json")).unwrap(),
            [("osd-level".into(), "0".into())]
        );

        let disabled = Settings {
            enabled: false,
            user_options: vec![MpvOption {
                name: "profile".into(),
                value: "fast".into(),
            }],
            use_mpv_osd: true,
            ..Settings::default()
        };
        assert_eq!(
            engine_options(&disabled, Path::new("settings.json")).unwrap(),
            [("osd-level".into(), "0".into())]
        );
    }

    #[test]
    fn enabled_logging_and_user_options_map_to_native_startup_settings() {
        let settings = Settings {
            enabled: true,
            logging_enabled: true,
            log_level: LogLevel::Warning,
            use_mpv_osd: true,
            user_options: vec![MpvOption {
                name: "profile".into(),
                value: "fast".into(),
            }],
            ..Settings::default()
        };
        let preferences_path = Path::new("C:/riina/preferences.json");
        let expected_log_path = preferences_path
            .with_file_name("native-player.log")
            .to_string_lossy()
            .into_owned();
        let options = engine_options(&settings, preferences_path).unwrap();
        assert_eq!(options[0], ("osd-level".into(), "1".into()));
        assert_eq!(options[1], ("log-file".into(), expected_log_path));
        assert_eq!(options[2], ("msg-level".into(), "all=warn".into()));
        assert_eq!(options[3], ("profile".into(), "fast".into()));
    }
}
