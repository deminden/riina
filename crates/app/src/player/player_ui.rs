#[cfg(target_os = "macos")]
mod application_tools;
mod audio_controls;
mod audio_equalizer;
mod catalog;
pub(crate) use catalog::selected_playlist_rows;
mod catalog_ime;
mod chapters;
mod context;
mod control_actions;
mod controller_arrows;
mod profile_playback;
mod volume_preference;
pub(crate) use profile_playback::ProfilePlaybackBinding;
mod delays;
mod dialogs;
mod discovery;
pub(crate) mod embedded_input;
mod engine_start;
mod features;
mod feedback;
mod fullscreen;
#[cfg(test)]
pub(crate) mod glue_tests;
mod hdr_output;
mod history_session;
mod idle_media;
pub(crate) use idle_media::StopDisposition;
pub(crate) mod lifecycle;
mod live_text;
mod media_actions;
mod media_scope;
mod music_mode;
mod playback_mailbox;
mod playlist_actions;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod playlist_drop;
mod playlist_error;
mod playlist_hover;
mod playlist_menu;
mod playlist_subtitles;
mod recent_activity;
mod type_selection;
#[cfg(target_os = "macos")]
pub(crate) use recent_activity::distinct_documents;
mod renderer_cache;
mod rendering;
mod startup;
mod thumbnail_actions;
mod transitions;
mod transport;
mod window_actions;
use feedback::clear_screenshot_preview;
mod initial_projection;
pub(crate) mod input;
pub(crate) use input::SeekGestures;
mod observation_dispatch;
mod observations;
mod observer_state;
mod stream_activity;
pub(in crate::player) use observer_state::ObserverId;
mod plugin_menus;
mod plugins;
mod subtitle_controls;
mod subtitle_menu;
mod video_controls;
pub(crate) mod video_filter_compatibility;
mod video_window_geometry;
pub(crate) use context::PlayerContext;
use context::bind;
use engine_start::EngineStart;
pub(super) use transitions::NavigationCapture;
mod session_preferences;

pub(crate) use plugin_menus::refresh_plugin_menu_shortcuts;
use plugin_menus::reorder_plugin_menu_rows;

use crate::{
    PlayerWindow, WelcomeWindow, media_open, platform, preference_load::LoadedPreferences,
    preferences::model::PreferenceModel,
};
use riina_core::Command;
use riina_mpv::Player;
use slint::ComponentHandle;
use std::rc::Rc;

pub(crate) fn help_menu_url(destination: &str) -> Option<&'static str> {
    match destination {
        "help" => Some("https://github.com/deminden/riina#status"),
        "github" => Some("https://github.com/deminden/riina"),
        // The repository README is the project's user-facing homepage.
        "website" => Some("https://github.com/deminden/riina#readme"),
        _ => None,
    }
}

#[cfg(test)]
mod help_menu_tests {
    use super::help_menu_url;

    #[test]
    fn documented_help_destinations_map_to_project_pages() {
        assert_eq!(
            help_menu_url("help"),
            Some("https://github.com/deminden/riina#status")
        );
        assert_eq!(
            help_menu_url("github"),
            Some("https://github.com/deminden/riina")
        );
        assert_eq!(
            help_menu_url("website"),
            Some("https://github.com/deminden/riina#readme")
        );
        assert_eq!(help_menu_url("unknown"), None);
    }
}

pub(crate) fn reorder_all_open_plugin_menus(order: &[String]) {
    let windows = input::open_player_windows();
    let model = riina_ui::row_model(
        order
            .iter()
            .cloned()
            .map(slint::SharedString::from)
            .collect::<Vec<_>>(),
    );
    for app in windows {
        app.set_plugin_menu_order(model.clone());
        reorder_plugin_menu_rows(&app, order);
    }
}

pub(crate) fn project_open_window_policy(owner: &PlayerWindow, always_open_new: bool) {
    owner
        .player_preferences()
        .set_open_in_new_player(always_open_new);
    for app in input::open_player_windows() {
        app.player_preferences()
            .set_open_in_new_player(always_open_new);
    }
}

pub(crate) fn show_osd_message(
    app: &PlayerWindow,
    text: impl Into<slint::SharedString>,
    keep_stopped: bool,
) {
    if !super::presentation::playback_osd_allowed(app) || app.crop_state().get_crop_editing() {
        return;
    }
    let visibility = if keep_stopped {
        crate::video_osd::Visibility::KeepStopped
    } else {
        crate::video_osd::Visibility::Normal
    };
    crate::video_osd::present(
        app,
        text,
        "",
        None,
        visibility,
        crate::video_osd::CaptionLayout::Ellipsis,
    );
}

pub(crate) fn show_subtitle_saved(app: &PlayerWindow) {
    show_notice(
        app,
        app.global::<riina_ui::PlaybackFeedbackText>()
            .get_subtitle_saved(),
        "",
    );
}

/// Show a message over the open file even when playback feedback is turned off.
pub(crate) fn show_notice(
    app: &PlayerWindow,
    text: impl Into<slint::SharedString>,
    detail: impl Into<slint::SharedString>,
) {
    if app.get_loaded()
        && !app.music_mode_state().get_music_mode()
        && !app.crop_state().get_crop_editing()
    {
        crate::video_osd::present(
            app,
            text,
            detail,
            None,
            crate::video_osd::Visibility::Required,
            crate::video_osd::CaptionLayout::Wrap,
        );
    }
}

enum SessionResource<T> {
    Live(T),
    #[cfg(test)]
    Recorded(glue_tests::DropProbe),
}

pub(crate) struct UiSession {
    // Native callbacks retain senders only. Field order keeps the target alive
    // until this sole native player owner has joined its decoder worker.
    player: Option<SessionResource<Player>>,
    platform_extras: platform::SessionExtras,
    _plugins: plugins::RuntimeSession,
    application: ApplicationServices,
    debug_information: crate::debug_dump::Registration,
    window_menu: platform::window_menu::Registration,
    _presentation: Option<SessionResource<platform::NativePresentation>>,
    _live_text_timer: Option<Rc<slint::Timer>>,
    _preference_recovery_notice: Option<Rc<crate::repeating_timer::RepeatingTimer>>,
    observer_state: observer_state::ObserverRegistration,
    // The repeated sampler is held for the same lifetime as the player window.
    _appearance_timer: Rc<crate::repeating_timer::RepeatingTimer>,
    features: features::PlaybackFeatures,
    pub(crate) preference_model: PreferenceModel,
    preference_state: session_preferences::SessionState,
}

impl UiSession {
    pub(super) fn prepare_to_close(&self) {
        self.observer_state.retire_media_preparation();
        self.features.display_blackout.retire();
        self.features.fullscreen.retire();
        self.debug_information.retire();
        self.window_menu.retire();
        self.observer_state.release_power();
        self.observer_state.release_touch_bar();
        self.platform_extras.prepare_to_close();
    }

    pub(crate) fn player(&self) -> Option<&Player> {
        match self.player.as_ref()? {
            SessionResource::Live(player) => Some(player),
            #[cfg(test)]
            SessionResource::Recorded(_) => None,
        }
    }

    pub(crate) fn open_browser_link(
        &self,
        app: &PlayerWindow,
        link: crate::browser_links::Link,
    ) -> Result<(), String> {
        let player = self.player().ok_or("The playback engine is unavailable")?;
        let append = link.enqueue && media_open::has_playlist(app);
        let presentation = link.launch.presentation;
        let playback = link.playback(append);
        let is_stream = !append && media_open::validate_url(&playback.path).is_ok();
        if is_stream {
            self.application.open_url.open_browser_stream(
                app,
                &player.command_sender(),
                playback,
            )?;
        } else if append {
            super::playlist_edits::submit_addition(
                app,
                &player.command_sender(),
                Command::OpenMediaLink(playback),
            )?;
        } else {
            media_open::invalidate(app);
            player.send(Command::OpenMediaLink(playback))?;
            crate::diagnostics::progress(app, "Opening…");
        }
        if append {
            if let Some(presentation) = presentation {
                observation_dispatch::apply_startup_presentation(app, presentation);
            }
        } else {
            if let Some(presentation) = presentation {
                self.observer_state
                    .queue_startup_presentation(app.get_media_request_generation(), presentation);
            }
        }
        Ok(())
    }

    pub(crate) fn release_player(&mut self) {
        if let Some(player) = self.player.take() {
            match player {
                SessionResource::Live(player) => drop(player),
                #[cfg(test)]
                SessionResource::Recorded(probe) => drop(probe),
            }
        }
    }
}

impl Drop for UiSession {
    fn drop(&mut self) {
        self.prepare_to_close();
        // Release session ownership before its presentation on every platform.
        // Native playback joins here; GL callbacks retain their player until the
        // renderer has released its surface during RenderingTeardown.
        self.release_player();
    }
}

struct SessionStartup {
    engine: EngineStart,
    media_geometry: crate::window_aspect::MediaGeometry,
    application: ApplicationServices,
}

pub(crate) use plugins::ApplicationPlugins;
pub(crate) use startup::InitialMedia;

#[derive(Clone, Default)]
pub(crate) struct ApplicationServices {
    pub(crate) plugins: Rc<ApplicationPlugins>,
    pub(crate) filters: Rc<crate::video_filter_window::ApplicationFilters>,
    pub(crate) history: Rc<crate::playback_history_window::ApplicationHistory>,
    pub(crate) inspector: Rc<crate::auxiliary_windows::media_inspector::ApplicationInspector>,
    pub(crate) logs: Rc<crate::log_viewer::ApplicationLogViewer>,
    pub(crate) debug_information: Rc<crate::debug_dump::ApplicationDebugInformation>,
    window_menu: platform::window_menu::Application,
    pub(crate) highlights: Rc<crate::auxiliary_windows::release_highlights::ReleaseHighlights>,
    pub(crate) open_url: Rc<crate::auxiliary_windows::open_url::ApplicationOpenUrl>,
    pub(crate) open_errors: Rc<crate::auxiliary_windows::media_open_error::OpenErrors>,
    pub(crate) about: Rc<crate::about_window::ApplicationAbout>,
    recents: Rc<recent_activity::ApplicationRecents>,
    pub(crate) updates: Rc<crate::updates::ApplicationUpdates>,
    power: Rc<crate::playback_power::ApplicationPower>,
    profile_playback: Rc<profile_playback::ProfilePlayback>,
    touch_bars: platform::player_touch_bar::Application,
    pub(crate) settings: platform::application_settings::Owner,
}

impl ApplicationServices {
    pub(crate) fn present_release_highlights(
        &self,
        app: &PlayerWindow,
        welcome: Option<&WelcomeWindow>,
    ) {
        self.highlights.show_first_launch(app, welcome);
    }

    fn connect_preferences(
        &self,
        app: &PlayerWindow,
        context: &PlayerContext,
        session: &startup::PreparedSession,
        presentation: Option<&platform::NativePresentation>,
    ) {
        self.updates
            .connect(app, presentation, context.preferences_path());
        let preferences = context.preferences().snapshot();
        self.power.initialize(preferences.playback_power);
        self.logs.connect(
            app,
            context.preferences_path(),
            preferences.advanced.log_level,
        );
        self.inspector.connect(
            app,
            context.playback().clone(),
            context.commands().clone(),
            context.preferences_path(),
        );
        self.highlights.connect(app);
        self.about.connect(app, context.playback().clone());
        self.settings
            .font_picker()
            .connect_player(app, context.commands());
        let profile = self.profile_playback.connect(app, context);
        session_preferences::connect(
            app,
            context,
            &session.history,
            &session.recent.activity,
            self,
            profile,
        );
    }

    fn bind_playback(
        &self,
        app: &PlayerWindow,
        observer: &observer_state::ObserverRegistration,
        timers: features::PlaybackTimers,
        native_engine: bool,
        volume: &Rc<volume_preference::VolumePreference>,
    ) {
        observer.bind_volume(volume);
        let power = native_engine.then(|| self.power.attach(app));
        observer.bind_playback(timers, power);
    }
}

pub(crate) fn configure_player(
    app: &PlayerWindow,
    native: Option<platform::NativePresentation>,
    media: InitialMedia,
    welcome: Option<&WelcomeWindow>,
    loaded: LoadedPreferences,
    media_geometry: crate::window_aspect::MediaGeometry,
    application: ApplicationServices,
) -> Result<UiSession, Box<dyn std::error::Error>> {
    configure_with_engine(
        app,
        native,
        media,
        welcome,
        loaded,
        SessionStartup {
            engine: EngineStart::Native,
            media_geometry,
            application,
        },
    )
}

fn player_display(
    welcome: Option<&WelcomeWindow>,
    native: Option<&platform::NativePresentation>,
) -> crate::player::surface::PlayerDisplay {
    crate::player::surface::PlayerDisplay {
        welcome: welcome.map(slint::ComponentHandle::as_weak),
        host: native.map(platform::NativePresentation::host),
    }
}

/// The session's preference model and the context its player callbacks share.
fn player_context(
    app: &PlayerWindow,
    command_sender: &riina_mpv::CommandSender,
    session: &startup::PreparedSession,
) -> (PreferenceModel, PlayerContext) {
    let preference_model = PreferenceModel::new(session.prefs_path.clone(), session.prefs.clone());
    let context = PlayerContext::new(
        app,
        command_sender.clone(),
        session.projection.latest_playback.clone(),
        preference_model.clone(),
        session.plugin_host_handle.clone(),
        session.prefs_path.clone(),
    );
    (preference_model, context)
}

/// Start the engine, restore the saved player state and hand the engine to plugins.
fn start_engine(
    app: &PlayerWindow,
    engine_start: EngineStart,
    native: Option<&platform::NativePresentation>,
    engine_options: riina_mpv::StartupOptions,
    notify: impl Fn(std::sync::Arc<riina_core::Playback>) + Send + 'static,
    restore: startup::PlayerRestore<'_>,
    plugin_host: &mut Option<crate::plugin_host::PluginHost>,
) -> Result<(Option<Player>, riina_mpv::CommandSender), Box<dyn std::error::Error>> {
    let (player, command_sender) = engine_start
        .start(native, engine_options, notify)
        .inspect_err(|error| crate::diagnostics::notice(app, error.clone()))
        .map_err(std::io::Error::other)?;
    startup::apply_player_preferences(
        &command_sender,
        restore.prefs,
        restore.audio_equalizer,
        restore.launch_pause,
    )?;
    if let Some(host) = plugin_host {
        host.attach_player(command_sender.clone());
    }
    Ok((player, command_sender))
}

fn configure_with_engine(
    app: &PlayerWindow,
    native: Option<platform::NativePresentation>,
    media: startup::InitialMedia,
    welcome: Option<&WelcomeWindow>,
    loaded: LoadedPreferences,
    SessionStartup {
        engine: engine_start,
        media_geometry,
        application,
    }: SessionStartup,
) -> Result<UiSession, Box<dyn std::error::Error>> {
    let startup::PreparedStartup {
        mut session,
        engine_options,
        observation,
    } = startup::prepare(
        app,
        native.as_ref(),
        welcome,
        &engine_start,
        loaded,
        media_geometry.clone(),
        media.startup_context(&application),
    )?;
    let prefs = &session.prefs;
    let prefs_path = &session.prefs_path;
    let volume = application.profile_playback.volume(prefs_path, prefs);
    let opening_volume =
        startup::initial_volume(prefs, media.launch.volume, volume.pending_level());
    let latest_playback = &session.projection.latest_playback;
    let observer_state = observation.observer_state;
    let notify = move |state| observation.notification.publish(state);
    let capture_transition_first = engine_start.captures_before_navigation(native.is_some());
    let (player, command_sender) = start_engine(
        app,
        engine_start,
        native.as_ref(),
        engine_options,
        notify,
        startup::PlayerRestore {
            prefs,
            audio_equalizer: &session.audio_equalizer,
            launch_pause: media.launch.pause,
        },
        &mut session.plugin_host,
    )?;
    let resize_filter = native
        .is_none()
        .then(|| crate::window_aspect::connect_with_target(app, None, &media_geometry));
    let display = player_display(welcome, native.as_ref());
    let window_menu = application.window_menu.register(app, &display);
    let installed = features::install(
        app,
        features::Inputs {
            native: native.as_ref(),
            display,
            commands: &command_sender,
            playback: latest_playback,
            prefs_path,
            history: &session.history,
            history_window: &application.history,
            plugin_host: session.plugin_host_handle.as_ref(),
            plugin_ui: &session.plugin_ui,
            filters: &session.filters,
            crop_editor: &observation.crop_editor,
            automatic_music: &observation.automatic_music,
            transition_release_generation: &observation.transition_release_generation,
            picture_in_picture: &session.picture_in_picture,
            system_media: &session.projection.system_media,
            capture_transition_first,
            resize_filter,
        },
    );
    application.bind_playback(
        app,
        &observer_state,
        installed.timers,
        player.is_some(),
        &volume,
    );
    let (preference_model, context) = player_context(app, &command_sender, &session);
    if player.is_some() {
        observer_state.bind_window_properties(app, &command_sender, &installed.guards.fullscreen);
    }
    observer_state.bind_video_filter_compatibility(&context, &application.profile_playback);
    control_actions::install(
        app,
        control_actions::Inputs {
            context: &context,
            seek_gestures: installed.seek_gestures,
            native: native.as_ref(),
            screenshot_scratch: observation.screenshot_scratch,
            feedback_video_osd: observation.feedback_video_osd,
            audio_equalizer: &session.audio_equalizer,
            subtitle_assignments: installed.subtitle_assignments,
        },
    );
    application.connect_media_actions(app, native.as_ref(), welcome, &session, &command_sender);
    observer_state.bind_open_url(&application.open_url);
    startup::activate_output(
        app,
        native.is_some(),
        player.as_ref(),
        &command_sender,
        opening_volume,
        startup::InitialOpen {
            media,
            playback: latest_playback.clone(),
            plugins: session.plugin_host_handle.clone(),
            observer: observer_state.id(),
        },
        &session.picture_in_picture,
    )?;
    application.connect_preferences(app, &context, &session, native.as_ref());
    observer_state.bind_touch_bar(application.touch_bars.install(
        app,
        &context,
        &installed.timeline_samples,
    ));
    let debug_information = application.debug_information.connect(app, latest_playback);
    let (platform_extras, plugin_runtime) = session.plugin_ui.finish(
        session.plugin_host,
        session.projection.system_media,
        session.picture_in_picture,
        installed.scroll_monitor,
    );
    Ok(UiSession {
        player: player.map(SessionResource::Live),
        platform_extras,
        _plugins: plugin_runtime,
        application,
        debug_information,
        window_menu,
        _presentation: native.map(SessionResource::Live),
        _live_text_timer: installed.live_text_timer,
        _preference_recovery_notice: session.recovery.and_then(|recovery| recovery.announce(app)),
        observer_state,
        _appearance_timer: session.projection.appearance_timer,
        features: installed.guards,
        preference_model,
        preference_state: session_preferences::SessionState {
            volume,
            audio_equalizer: session.audio_equalizer,
            recent: session.recent,
            history: session.history,
            latest_playback: session.projection.latest_playback,
        },
    })
}

impl ApplicationServices {
    fn connect_media_actions(
        &self,
        app: &PlayerWindow,
        native: Option<&platform::NativePresentation>,
        welcome: Option<&WelcomeWindow>,
        session: &startup::PreparedSession,
        commands: &riina_mpv::CommandSender,
    ) {
        let weak = app.as_weak();
        let open_errors = self.open_errors.clone();
        app.on_file_selection_failed(move |kind, detail| {
            if let Some(app) = weak
                .upgrade()
                .filter(PlayerWindow::get_player_manager_ready)
            {
                crate::diagnostics::progress(&app, "");
                let dark = app.appearance().get_dark_theme();
                match kind {
                    riina_ui::FileSelectionError::Empty => open_errors.nothing_to_open(dark),
                    riina_ui::FileSelectionError::Failed => open_errors.report(detail.into(), dark),
                }
            }
        });
        media_actions::install(
            app,
            media_actions::Context {
                open_url: &self.open_url,
                commands,
                open_host: native.map(platform::NativePresentation::host),
                welcome,
                recent: &session.recent,
                prefs_path: &session.prefs_path,
                latest_playback: &session.projection.latest_playback,
            },
        );
        window_actions::install_lifecycle(app, welcome);
    }
}

#[cfg(test)]
mod welcome_tests {
    use super::startup::resume_engine_options;

    #[test]
    fn startup_options_configure_resume_and_subtitle_autoload() {
        let directory = std::path::Path::new("profile/watch-later");
        let enabled = resume_engine_options(
            directory,
            true,
            &riina_core::network_preferences::Connection::default(),
            &riina_core::network_preferences::Cache::default(),
            &riina_core::network_preferences::OnlineVideos::default(),
        )
        .unwrap();
        assert_eq!(enabled[0].0, "watch-later-directory");
        assert_eq!(enabled[0].1, directory.to_string_lossy());
        assert_eq!(enabled[1], ("save-position-on-quit".into(), "yes".into()));
        assert_eq!(enabled[2], ("resume-playback".into(), "yes".into()));
        assert_eq!(enabled[3], ("sub-auto".into(), "no".into()));
        assert_eq!(enabled[4], ("rtsp-transport".into(), "tcp".into()));
        assert_eq!(enabled[5], ("cache".into(), "yes".into()));
        assert_eq!(enabled[8], ("cache-secs".into(), "36000".into()));
        assert_eq!(enabled[10], ("ytdl".into(), "yes".into()));
        assert_eq!(enabled[11], ("ytdl-raw-options".into(), "".into()));

        let disabled = resume_engine_options(
            directory,
            false,
            &riina_core::network_preferences::Connection::default(),
            &riina_core::network_preferences::Cache::default(),
            &riina_core::network_preferences::OnlineVideos::default(),
        )
        .unwrap();
        assert_eq!(disabled[1].1, "no");
        assert_eq!(disabled[2].1, "no");
    }
}
