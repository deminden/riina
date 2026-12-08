//! AppKit menu actions and tools that can outlive a player.
use super::ApplicationServices;
use crate::platform::application_settings;
use riina_core::audio_preferences::OutputDevice;
use std::{rc::Rc, sync::Arc};

impl ApplicationServices {
    pub(crate) fn show_application_settings(
        &self,
        path: &std::path::Path,
        loaded: crate::preference_load::LoadedPreferences,
        pane: Option<i32>,
    ) -> Result<(), String> {
        let settings = self.settings.profile();
        if settings
            .show_visible(pane)
            .map_err(|error| error.to_string())?
        {
            return Ok(());
        }
        let mut saved = loaded.preferences;
        let subtitle_credentials =
            crate::online_subtitles_credentials::restore_preferences(&mut saved);
        let status = loaded
            .recovery
            .map(|recovery| recovery.notice())
            .or_else(|| subtitle_credentials.err().map(String::from));
        let history = Rc::downgrade(&self.history);
        let recent = self.recents.for_profile(path, &saved, true);
        let history_path = path.to_owned();
        let clear = move || {
            let history = history.upgrade().ok_or("Playback History is unavailable")?;
            let removed = history.clear_from_settings(&history_path)?;
            let cleared = recent.clear_for_history().map_err(String::from);
            let synced = history.sync_plugins(&[]).map_err(String::from);
            crate::platform::browser_activation::refresh_idle_menu();
            cleared.and(synced)?;
            Ok(removed)
        };
        self.configure_application_updates(path, &saved);
        self.power.initialize(saved.playback_power);
        let baseline = saved.clone();
        let profile = Rc::clone(&self.profile_playback);
        let profile_path = path.to_owned();
        let committed = move |changes: application_settings::ProfileChanges| {
            if let Some(controller) = changes.controller {
                profile.publish_players(&profile_path, controller);
            }
            profile.adopt_application_audio(&profile_path, &changes.audio);
            if let Some(connection) = changes.connection {
                profile.publish_connection(&profile_path, &connection);
            }
            if let Some(cache) = changes.cache {
                profile.publish_application_cache(&profile_path, &cache);
            }
            if let Some(controls) = changes.controls {
                profile.adopt_application_controls(&profile_path, &controls);
            }
            if let Some(enabled) = changes.always_float_on_top {
                profile.publish_always_float_on_top(&profile_path, enabled);
            }
            if let Some(font) = changes.subtitle_font {
                profile.adopt_application_font(&profile_path, &font);
            }
            if let Some(style) = changes.subtitle_border_style {
                profile.adopt_application_subtitle_border_style(&profile_path, style);
            }
            if let Some(settings) = changes.subtitle_auto_load {
                profile.adopt_application_subtitle_auto_load(&profile_path, &settings);
            }
            if let Some(settings) = changes.key_bindings {
                profile.publish_key_bindings(&profile_path, &settings);
            }
        };
        settings.show(path, saved, clear, committed, |window| {
            self.settings.font_picker().connect_settings(window);
            settings.observe_audio_devices(window, self.application_audio_devices(path));
            self.profile_playback.form.register(path, window);
            self.profile_playback
                .connect_key_binding_files(path, window);
            if let Some(pane) = pane {
                window.set_selected_pane(pane);
            }
            let report = application_settings::application_status(window);
            self.updates.connect_settings(window, report.clone());
            self.updates.refresh_settings(window);
            self.power
                .connect_settings(window, path, &baseline, report.clone());
            self.power.refresh_settings(window);
            if let Some(status) = status {
                report(status);
            }
            let plugin_host = self
                .plugins
                .host(path)
                .inspect_err(|error| report(error.clone()))
                .ok();
            crate::plugin_preferences::connect(window, path, plugin_host, None);
            let logs = Rc::downgrade(&self.logs);
            let path_for_logs = path.to_owned();
            application_settings::configure_application_actions(window, path, move || {
                let Some(logs) = logs.upgrade() else { return };
                let level = crate::preference_load::read_valid(&path_for_logs)
                    .ok()
                    .flatten()
                    .map_or(baseline.advanced.log_level, |saved| {
                        saved.advanced.log_level
                    });
                if let Err(error) = logs.show(None, &path_for_logs, level) {
                    report(error.to_string());
                }
            });
        })
    }

    fn application_audio_devices(
        &self,
        path: &std::path::Path,
    ) -> impl Fn() -> Arc<Vec<OutputDevice>> + 'static {
        let profile = Rc::downgrade(&self.profile_playback);
        let path = path.to_owned();
        move || {
            profile
                .upgrade()
                .map(|profile| profile.available_audio_devices(&path))
                .unwrap_or_default()
        }
    }

    pub(crate) fn open_plugin_archive(&self, path: String) -> Result<(), String> {
        self.settings.profile().install_plugin_archive(path.into())
    }

    pub(crate) fn configure_application_updates(
        &self,
        path: &std::path::Path,
        preferences: &riina_core::Preferences,
    ) {
        self.updates.configure_application(path, preferences);
    }

    pub(crate) fn show_application_updates(
        &self,
        path: &std::path::Path,
        preferences: &riina_core::Preferences,
    ) -> Result<(), slint::PlatformError> {
        self.configure_application_updates(path, preferences);
        self.updates.show_from_application()
    }

    pub(crate) fn record_application_documents(
        &self,
        profile: &std::path::Path,
        preferences: &riina_core::Preferences,
        paths: &[String],
    ) {
        if !preferences.record_recent_files {
            return;
        }
        let recents = self.recents.for_profile(profile, preferences, true);
        if let Err(error) = recents.record_selections(paths.iter().cloned()) {
            crate::diagnostics::warn!("{error}");
        }
    }

    pub(crate) fn clear_application_documents(
        &self,
        profile: &std::path::Path,
        preferences: &riina_core::Preferences,
    ) -> Result<(), String> {
        self.recents
            .for_profile(profile, preferences, true)
            .clear_documents()
            .map_err(String::from)
    }

    pub(crate) fn project_application_documents(
        &self,
        profile: &std::path::Path,
        preferences: &riina_core::Preferences,
        documents: &[riina_core::RecentMedia],
    ) -> Result<(), String> {
        self.recents
            .for_profile(profile, preferences, true)
            .project_native_documents(documents)
            .map_err(String::from)
    }

    pub(crate) fn show_application_logs(
        &self,
        path: &std::path::Path,
        level: riina_core::advanced_preferences::LogLevel,
    ) -> Result<(), slint::PlatformError> {
        self.logs.show(None, path, level)
    }
}
