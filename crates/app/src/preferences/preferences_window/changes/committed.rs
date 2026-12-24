//! Project a persisted edit and notify the owners of live settings.
use slint::ComponentHandle;

use super::CredentialStore;
use crate::{
    PlayerWindow, PreferencesWindow, osd_preferences::Settings as Osd,
    preferences::model::PreferenceModel,
};
use riina_core::{
    online_subtitles::Preferences as SubtitleProviders,
    pip_preferences::Settings as PictureInPicture,
    thumbnail_preferences::Settings as ThumbnailPreview,
};

pub(super) struct PreviousValues<'a> {
    pub(super) pause_when_open: bool,
    pub(super) resume_last_position: bool,
    pub(super) record_playback_history: bool,
    pub(super) assrt_token: &'a str,
}

pub(super) fn project(
    app: &PlayerWindow,
    window: &PreferencesWindow,
    model: &PreferenceModel,
    credentials: &CredentialStore,
    previous: PreviousValues<'_>,
    restart_notice: Option<&str>,
) {
    let player_preferences = app.player_preferences();
    let saved = model.snapshot();
    crate::screenshot_preferences::install(app, &saved.screenshot);
    player_preferences.set_show_chapter_pos(saved.show_chapter_pos);
    super::super::general_policy::install_player(app, &saved);
    crate::player_ui::project_open_window_policy(app, saved.allow_multiple_windows);
    model.write_player::<ThumbnailPreview>(app);
    project_subtitle_providers(
        app,
        window,
        &saved.online_subtitles,
        previous.assrt_token,
        credentials,
    );
    model.retain_subtitle_credentials(app);
    model.write_player::<PictureInPicture>(app);
    app.set_live_text_enabled(saved.live_text_enabled);
    let icc_changed = player_preferences.get_load_icc_profile() != saved.load_icc_profile;
    player_preferences.set_load_icc_profile(saved.load_icc_profile);
    if icc_changed {
        app.invoke_refresh_hdr_output();
    }
    player_preferences.set_default_hdr_mode_enabled(saved.hdr_enabled);
    player_preferences.set_disable_animations(saved.disable_animations);
    app.appearance()
        .set_appearance_mode(saved.theme_material.index());
    let dark = crate::appearance_preferences::window_is_dark(app.window(), saved.theme_material);
    crate::auxiliary_windows::appearance::set_player_theme(app, dark);
    model.write_player::<Osd>(app);
    let previous_controller = crate::osc_preferences::player_controller_options(app);
    model.write_player::<riina_core::osc_preferences::Settings>(app);
    if previous_controller != saved.control_bar.controller {
        app.control_actions().invoke_publish_controller_options();
    }
    crate::player::window_level::apply_preference(app, saved.always_float_on_top);
    app.layout_state()
        .set_always_show_on_top_icon(saved.always_show_on_top_icon);
    model.write_player::<riina_core::control_preferences::Settings>(app);
    model.write_player::<riina_core::liquid_glass::SurfaceSettings>(app);
    if let Some(message) = restart_notice {
        crate::diagnostics::notice(app, message);
    }
    if player_preferences.get_pause_when_open() != previous.pause_when_open {
        app.invoke_pause_when_open_changed(player_preferences.get_pause_when_open());
    }
    if player_preferences.get_resume_last_position() != previous.resume_last_position {
        app.invoke_resume_last_position_changed(player_preferences.get_resume_last_position());
    }
    if player_preferences.get_record_playback_history() != previous.record_playback_history {
        app.invoke_record_playback_history_changed(
            player_preferences.get_record_playback_history(),
        );
    }
    app.invoke_recent_files_visibility_changed();
}

fn project_subtitle_providers(
    app: &PlayerWindow,
    window: &PreferencesWindow,
    selected: &SubtitleProviders,
    previous_assrt_token: &str,
    credentials: &CredentialStore,
) {
    let player_preferences = app.player_preferences();
    if selected.api_key == player_preferences.get_open_subtitles_api_key().as_str() {
        crate::online_subtitles_preferences::install_player(app, selected);
    } else {
        match (credentials.open_subtitles)(&selected.api_key) {
            Ok(()) => crate::online_subtitles_preferences::install_player(app, selected),
            Err(error) => {
                let mut retained = selected.clone();
                retained.api_key = player_preferences.get_open_subtitles_api_key().to_string();
                crate::online_subtitles_preferences::install_player(app, &retained);
                window
                    .subtitle_settings()
                    .set_open_subtitles_api_key(retained.api_key.into());
                crate::diagnostics::notice(app, error.to_string());
            }
        }
    }
    if selected.assrt_token != previous_assrt_token
        && let Err(error) = (credentials.assrt)(&selected.assrt_token)
    {
        let mut retained = selected.clone();
        retained.api_key = player_preferences.get_open_subtitles_api_key().to_string();
        retained.assrt_token = previous_assrt_token.into();
        crate::online_subtitles_preferences::install_player(app, &retained);
        window
            .subtitle_settings()
            .set_assrt_token(retained.assrt_token.into());
        crate::diagnostics::notice(app, error.to_string());
    }
}
