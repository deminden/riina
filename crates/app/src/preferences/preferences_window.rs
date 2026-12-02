//! Own the preferences window and its platform dialogs and refresh timers.
mod changes;
mod construction;
mod folder;
pub(crate) mod general_policy;
mod help;
mod key_bindings;
mod live;
mod music_mode;
mod owner;
pub(crate) mod profile_window;
mod refresh;
mod timers;

use super::model::PreferenceModel;
use crate::{PlayerWindow, platform::application_settings};
use refresh::refresh;
use riina_ui::PlayerMenuActions;
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

pub(crate) struct Session {
    pub(crate) decoder_player: riina_mpv::CommandSender,
    pub(crate) path: PathBuf,
    pub(crate) model: PreferenceModel,
    pub(crate) latest_playback: crate::PlaybackStore,
    pub(crate) plugin_host: Option<crate::plugin_host::PluginHostHandle>,
    pub(crate) updates: Rc<crate::updates::ApplicationUpdates>,
    pub(crate) power: Rc<crate::playback_power::ApplicationPower>,
    pub(crate) application_settings: application_settings::Owner,
    pub(crate) profile: crate::player_ui::ProfilePlaybackBinding,
}

pub(crate) fn connect(
    app: &PlayerWindow,
    Session {
        decoder_player,
        path,
        model,
        latest_playback,
        plugin_host,
        updates,
        power,
        application_settings,
        profile,
    }: Session,
    clear_history: impl Fn() -> Result<usize, String> + Clone + 'static,
) {
    let baseline = model.snapshot();
    let current = Rc::new(RefCell::new(None::<crate::PreferencesWindow>));
    music_mode::connect(app, current.clone(), path.clone(), model.clone());
    application_settings.bind_plugin_archive(app, &current);
    let timers = timers::VisibleSettings::default();
    connect_controller_options(app, current.clone());
    connect_subtitle_catalog(app, current.clone());
    let parent = app.as_weak();
    app.global::<PlayerMenuActions>()
        .on_open_preferences(move || {
            let Some(app) = parent.upgrade() else { return };
            if app.global::<riina_ui::PlayerCropState>().get_crop_editing()
                || app
                    .global::<riina_ui::PlayerDialogState>()
                    .get_dialog_open()
            {
                return;
            }
            if application_settings.redirect_to_visible(&app) {
                return;
            }
            let existing = current.borrow().as_ref().map(ComponentHandle::clone_strong);
            let window = if let Some(window) = existing {
                if window.get_font_picker_open() {
                    window.invoke_raise_font_picker();
                    return;
                }
                window
            } else {
                let Some(window) = construction::create(
                    &app,
                    construction::Inputs {
                        baseline: &baseline,
                        path: &path,
                        model: &model,
                        player: &decoder_player,
                        playback: &latest_playback,
                        plugin: plugin_host.as_ref(),
                        profile: &profile,
                    },
                    clear_history.clone(),
                ) else {
                    return;
                };
                application_settings.font_picker().connect_settings(&window);
                let owner = app.as_weak();
                let report = move |message| {
                    if let Some(app) = owner.upgrade() {
                        crate::diagnostics::report(&app, message);
                    }
                };
                updates.connect_settings(&window, report.clone());
                power.connect_settings(&window, &path, &baseline, report);
                timers.install_close(&window);
                *current.borrow_mut() = Some(window.clone_strong());
                window
            };
            let target_pane = app.get_preferences_target_pane();
            if target_pane >= 0 {
                window.set_selected_pane(target_pane);
                app.set_preferences_target_pane(-1);
            }
            let saved = crate::preference_load::read_valid(&path)
                .ok()
                .flatten()
                .unwrap_or_else(|| model.snapshot());
            model.adopt_committed(|prefs| {
                prefs.subtitle_font.clone_from(&saved.subtitle_font);
                prefs
                    .subtitle_other
                    .default_encoding
                    .clone_from(&saved.subtitle_other.default_encoding);
                prefs.force_dedicated_gpu = saved.force_dedicated_gpu;
                prefs.audio.clone_from(&saved.audio);
            });
            app.global::<riina_ui::PlayerPreferences>()
                .set_subtitle_default_encoding(saved.subtitle_other.default_encoding.into());
            window
                .global::<crate::SubtitleSettingsState>()
                .set_subtitle_font(saved.subtitle_font.into());
            window
                .global::<crate::VideoSettingsState>()
                .set_force_dedicated_gpu(saved.force_dedicated_gpu);
            let stored_audio = saved.audio;
            let available_devices = latest_playback
                .lock()
                .map(|playback| playback.audio_devices.clone())
                .unwrap_or_default();
            crate::audio_preferences::install_window(&window, &stored_audio, &available_devices);
            refresh(&window, &app);
            window.invoke_refresh_utility_sizes_if_selected();
            updates.refresh_settings(&window);
            power.refresh_settings(&window);
            if let Err(error) =
                crate::windows::frame_autosave::show_settings(&window, Some(&app), &path)
            {
                app.set_status(error.to_string().into());
                return;
            }
            timers.start(&window, latest_playback.clone(), available_devices);
            let weak = window.as_weak();
            // Settings is already visible. Deferred focus can expire with the window.
            let _ = slint::spawn_local(async move {
                if let Some(window) = weak.upgrade()
                    && let Ok(native) = window.window().winit_window().await
                {
                    native.focus_window();
                }
            });
        });
}

fn connect_subtitle_catalog(
    app: &PlayerWindow,
    preferences_window: Rc<RefCell<Option<crate::PreferencesWindow>>>,
) {
    let owner = app.as_weak();
    app.on_plugin_subtitle_catalog_changed(move || {
        if let Some(app) = owner.upgrade()
            && let Some(window) = preferences_window.borrow().as_ref()
        {
            crate::online_subtitles_preferences::refresh_catalog(window, &app);
        }
    });
}

fn connect_controller_options(
    app: &PlayerWindow,
    window: Rc<RefCell<Option<crate::PreferencesWindow>>>,
) {
    let owner = app.as_weak();
    app.global::<riina_ui::PlayerControlActions>()
        .on_refresh_controller_options(move || {
            if let Some(app) = owner.upgrade()
                && let Some(window) = window.borrow().as_ref()
            {
                let options = crate::osc_preferences::player_controller_options(&app);
                crate::osc_preferences::install_form_controller_options(window, options);
            }
        });
}
