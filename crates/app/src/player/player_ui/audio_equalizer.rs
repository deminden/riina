//! Keep the whole equalizer curve on the UI thread until native writes settle.
use crate::PlayerWindow;
use riina_core::{
    Playback,
    audio_equalizer::{MAX_GAIN_DB, MIN_GAIN_DB, ProfileId, Settings},
};
use riina_mpv::{CommandSender, EngineError};
use riina_ui::{PlaybackAudioState, PlayerControlActions, PlayerSidebarActions};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default)]
pub(super) struct Equalizer {
    settings: RefCell<Settings>,
    revision: Cell<u64>,
}

impl Equalizer {
    pub(super) fn new(app: &PlayerWindow, settings: Settings) -> Self {
        project_gains(app, settings.gains_db);
        project_profiles(app, &settings);
        Self {
            settings: RefCell::new(settings),
            revision: Cell::default(),
        }
    }

    pub(super) fn settings(&self) -> Settings {
        self.settings.borrow().clone()
    }

    pub(super) fn restore(&self, player: &CommandSender) -> Result<(), EngineError> {
        let gains = self.settings.borrow().gains_db;
        if gains.iter().any(|gain| *gain != 0.0) {
            self.submit(player, gains)?;
        }
        Ok(())
    }

    fn submit(&self, player: &CommandSender, gains: [f64; 10]) -> Result<(), EngineError> {
        let next = self.revision.get() + 1;
        player.send_audio_equalizer(gains, next)?;
        self.revision.set(next);
        Ok(())
    }

    pub(super) fn observe(
        &self,
        app: &PlayerWindow,
        state: &Playback,
        previous: Option<&Playback>,
    ) {
        if state.audio_equalizer_settled < self.revision.get()
            || previous.is_some_and(|old| {
                old.audio_equalizer_settled == state.audio_equalizer_settled
                    && old.audio_equalizer == state.audio_equalizer
            })
        {
            return;
        }
        if let Some(gains) = state.audio_equalizer {
            let mut local = self.settings.borrow_mut();
            if local.gains_db != gains {
                local.gains_db = gains;
                project_gains(app, gains);
            }
        }
    }
}

pub(super) fn install(app: &PlayerWindow, player: &CommandSender, equalizer: &Rc<Equalizer>) {
    let band_editor = equalizer.clone();
    let editor_player = player.clone();
    let weak = app.as_weak();
    app.global::<PlayerSidebarActions>()
        .on_set_audio_equalizer(move |index, value| {
            let Some(index) = usize::try_from(index).ok().filter(|index| *index < 10) else {
                return;
            };
            let value = f64::from(value);
            if !(MIN_GAIN_DB..=MAX_GAIN_DB).contains(&value) {
                return;
            }
            let Some(app) = weak.upgrade() else { return };
            let mut settings = band_editor.settings.borrow_mut();
            let mut gains = settings.gains_db;
            gains[index] = value;
            if let Err(error) = band_editor.submit(&editor_player, gains) {
                crate::diagnostics::report(&app, error);
                return;
            }
            settings.gains_db = gains;
            project_gains(&app, gains);
            if settings.selected_profile() != &ProfileId::Manual {
                settings.select_manual();
                project_profiles(&app, &settings);
            }
            drop(settings);
            app.global::<PlayerControlActions>().invoke_activity();
        });
    let profile_selector = equalizer.clone();
    let selector_player = player.clone();
    let weak = app.as_weak();
    app.global::<PlayerSidebarActions>()
        .on_select_audio_equalizer_profile(move |index| {
            let Some(app) = weak.upgrade() else { return };
            let Some(index) = usize::try_from(index).ok() else {
                app.set_status("Unknown audio equalizer profile".into());
                return;
            };
            let mut new_settings = profile_selector.settings();
            if let Err(error) = new_settings.select_profile_at(index) {
                crate::diagnostics::report(&app, error.to_string());
                return;
            }
            if let Err(error) = profile_selector.submit(&selector_player, new_settings.gains_db) {
                crate::diagnostics::report(&app, error);
                return;
            }
            *profile_selector.settings.borrow_mut() = new_settings;
            let settings = profile_selector.settings.borrow();
            project_gains(&app, settings.gains_db);
            project_profiles(&app, &settings);
        });
    let audio_eq_settings_for_validation = equalizer.clone();
    let weak = app.as_weak();
    app.global::<PlayerSidebarActions>()
        .on_validate_audio_equalizer_profile_name(move |name, mode| {
            let Some(app) = weak.upgrade() else {
                return "Audio equalizer settings are unavailable".into();
            };
            let visible_names = audio_equalizer_visible_profile_names(&app);
            if audio_equalizer_name_is_display_duplicate(name.as_str(), &visible_names) {
                return "An audio equalizer profile already has that name".into();
            }
            let settings = audio_eq_settings_for_validation.settings.borrow();
            let validation = match mode {
                1 => settings.validate_new_profile_name(name.as_str()),
                2 => settings.validate_renamed_profile_name(name.as_str()),
                _ => return "".into(),
            };
            validation
                .err()
                .map_or_else(slint::SharedString::default, |error| {
                    error.to_string().into()
                })
        });
    let audio_eq_settings_for_save = equalizer.clone();
    let weak = app.as_weak();
    app.global::<PlayerSidebarActions>()
        .on_save_audio_equalizer_profile(move |name| {
            let Some(app) = weak.upgrade() else {
                return false;
            };
            let visible_names = audio_equalizer_visible_profile_names(&app);
            if audio_equalizer_name_is_display_duplicate(name.as_str(), &visible_names) {
                app.set_status("An audio equalizer profile already has that name".into());
                return false;
            }
            let mut settings = audio_eq_settings_for_save.settings.borrow_mut();
            if let Err(error) = settings.save_profile(name.as_str()) {
                crate::diagnostics::report(&app, error.to_string());
                return false;
            }
            project_profiles(&app, &settings);
            true
        });
    let audio_eq_settings_for_rename = equalizer.clone();
    let weak = app.as_weak();
    app.global::<PlayerSidebarActions>()
        .on_rename_audio_equalizer_profile(move |replacement| {
            let Some(app) = weak.upgrade() else {
                return false;
            };
            let visible_names = audio_equalizer_visible_profile_names(&app);
            if audio_equalizer_name_is_display_duplicate(replacement.as_str(), &visible_names) {
                app.set_status("An audio equalizer profile already has that name".into());
                return false;
            }
            let mut settings = audio_eq_settings_for_rename.settings.borrow_mut();
            if let Err(error) = settings.rename_selected_profile(replacement.as_str()) {
                crate::diagnostics::report(&app, error.to_string());
                return false;
            }
            project_profiles(&app, &settings);
            true
        });
    let audio_eq_settings_for_delete = equalizer.clone();
    let weak = app.as_weak();
    app.global::<PlayerSidebarActions>()
        .on_delete_audio_equalizer_profile(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut settings = audio_eq_settings_for_delete.settings.borrow_mut();
            if let Err(error) = settings.remove_selected_profile() {
                crate::diagnostics::report(&app, error.to_string());
                return;
            }
            project_profiles(&app, &settings);
        });
}

fn project_gains(app: &PlayerWindow, gains: [f64; 10]) {
    app.global::<PlaybackAudioState>()
        .set_audio_equalizer_values(ModelRc::new(VecModel::from(
            gains.map(|gain| gain as f32).to_vec(),
        )));
}

fn project_profiles(app: &PlayerWindow, settings: &Settings) {
    let profile_ids = settings.profile_ids();
    let selected = settings.selected_profile();
    let selected_index = profile_ids
        .iter()
        .position(|id| id == selected)
        .unwrap_or(0);
    let is_user = matches!(selected, ProfileId::User(_));
    let audio = app.global::<PlaybackAudioState>();
    audio.set_audio_equalizer_profile_names(slint::ModelRc::new(slint::VecModel::from(
        profile_ids
            .iter()
            .map(|id| match id {
                ProfileId::Manual => "Manual".to_owned(),
                ProfileId::Preset(name) => name
                    .replace('_', " ")
                    .split_whitespace()
                    .map(|part| {
                        let mut chars = part.chars();
                        chars
                            .next()
                            .map(|first| first.to_uppercase().to_string() + chars.as_str())
                            .unwrap_or_default()
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
                ProfileId::User(name) => name.clone(),
            })
            .map(slint::SharedString::from)
            .collect::<Vec<_>>(),
    )));
    audio.set_audio_equalizer_profile_index(selected_index as i32);
    audio.set_audio_equalizer_user_profile_start_index(
        profile_ids
            .iter()
            .position(|id| matches!(id, ProfileId::User(_)))
            .unwrap_or(profile_ids.len()) as i32,
    );
    audio.set_audio_equalizer_can_delete_profile(is_user);
    audio.set_audio_equalizer_can_edit_profile(is_user);
    audio.set_audio_equalizer_can_save_profile(matches!(selected, ProfileId::Manual));
}

fn audio_equalizer_visible_profile_names(app: &PlayerWindow) -> Vec<String> {
    let names = app
        .global::<PlaybackAudioState>()
        .get_audio_equalizer_profile_names();
    (1..names.row_count())
        .filter_map(|index| names.row_data(index))
        .map(|name| name.to_string())
        .collect()
}

fn audio_equalizer_name_is_display_duplicate(name: &str, visible_names: &[String]) -> bool {
    visible_names.iter().any(|visible| visible == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_core::Command;

    #[test]
    fn duplicate_check_uses_the_visible_preset_and_user_profile_labels() {
        let visible_names = vec!["Flat".into(), "Rock".into(), "My mix".into()];
        assert!(audio_equalizer_name_is_display_duplicate(
            "Rock",
            &visible_names
        ));
        assert!(audio_equalizer_name_is_display_duplicate(
            "My mix",
            &visible_names
        ));
        assert!(!audio_equalizer_name_is_display_duplicate(
            "Manual",
            &visible_names
        ));
        assert!(!audio_equalizer_name_is_display_duplicate(
            "rock",
            &visible_names
        ));
    }

    #[test]
    fn band_edits_preserve_the_requested_curve_until_the_latest_native_read() {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        let equalizer = Rc::new(Equalizer::new(&app, Settings::default()));
        let (player, submissions) = CommandSender::recording(1);
        install(&app, &player, &equalizer);
        let actions = app.global::<PlayerSidebarActions>();
        let displayed_gains = || {
            app.global::<PlaybackAudioState>()
                .get_audio_equalizer_values()
        };
        let flat = Playback {
            audio_equalizer: Some([0.0; 10]),
            ..Playback::default()
        };

        actions.invoke_set_audio_equalizer(0, 3.5);
        equalizer.observe(&app, &flat, None);
        actions.invoke_set_audio_equalizer(9, -2.25);
        assert_eq!(displayed_gains().row_data(0), Some(3.5));
        assert_eq!(displayed_gains().row_data(9), Some(0.0));
        let mut gains = [0.0; 10];
        gains[0] = 3.5;
        assert_eq!(
            submissions.commands.try_recv().unwrap(),
            Command::AudioEqualizer(gains)
        );

        actions.invoke_set_audio_equalizer(9, -2.25);
        let first_reply = Playback {
            audio_equalizer: Some(gains),
            audio_equalizer_settled: 1,
            ..Playback::default()
        };
        equalizer.observe(&app, &first_reply, Some(&flat));
        gains[9] = -2.25;
        assert_eq!(
            submissions.commands.try_recv().unwrap(),
            Command::AudioEqualizer(gains)
        );
        assert_eq!(equalizer.settings().gains_db, gains);
        assert_eq!(displayed_gains().row_data(9), Some(-2.25));

        // A rejected native write settles with the actual curve from the engine.
        let corrected = Playback {
            audio_equalizer_settled: 2,
            ..first_reply.clone()
        };
        equalizer.observe(&app, &corrected, Some(&first_reply));
        assert_eq!(displayed_gains().row_data(9), Some(0.0));
        let external = Playback {
            audio_equalizer: Some([-1.0; 10]),
            ..corrected.clone()
        };
        equalizer.observe(&app, &external, Some(&corrected));
        assert_eq!(equalizer.settings().gains_db, [-1.0; 10]);
        assert_eq!(displayed_gains().row_data(0), Some(-1.0));

        let rock = ProfileId::Preset("rock".into());
        let index = equalizer
            .settings()
            .profile_ids()
            .iter()
            .position(|id| id == &rock)
            .unwrap();
        actions.invoke_select_audio_equalizer_profile(i32::try_from(index).unwrap());
        let profile = equalizer.settings();
        assert_eq!(profile.selected_profile(), &rock);
        assert_eq!(
            submissions.commands.try_recv().unwrap(),
            Command::AudioEqualizer(profile.gains_db)
        );
        equalizer.observe(&app, &external, Some(&corrected));
        actions.invoke_set_audio_equalizer(0, 1.25);
        let mut revised = profile.gains_db;
        revised[0] = 1.25;
        assert_eq!(
            submissions.commands.try_recv().unwrap(),
            Command::AudioEqualizer(revised)
        );
        assert_eq!(equalizer.settings().selected_profile(), &ProfileId::Manual);
    }
}
