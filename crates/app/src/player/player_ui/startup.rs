//! Build initial engine options and issue the saved player commands in startup order.
use super::{
    audio_equalizer::Equalizer,
    engine_start::EngineStart,
    hdr_output,
    history_session::{LoadedHistory, Tracking},
    initial_projection, live_text, observation_dispatch, plugins,
    recent_activity::RecentActivity,
};
use crate::ui_binding::bind;
use crate::{
    PlayerWindow, WelcomeWindow, platform,
    plugin_host::{PluginHost, PluginHostHandle},
    preference_load::{LoadedPreferences, Recovery},
    window_aspect::MediaGeometry,
};
use riina_core::{ColorOutput, Command, Preferences, sync::lock};
use riina_mpv::{CommandSender, Player, StartupOptions};
use slint::{ComponentHandle, Model, ModelRc, SharedString};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

type EngineOptions = Vec<(String, String)>;

pub(super) struct PreparedSettings {
    pub(super) prefs: Preferences,
    pub(super) recovery: Option<Recovery>,
    pub(super) audio_equalizer: Rc<Equalizer>,
    pub(super) history: LoadedHistory,
}

pub(super) fn prepare_settings(
    app: &PlayerWindow,
    prefs_path: &Path,
    loaded: LoadedPreferences,
    use_system_services: bool,
) -> PreparedSettings {
    let plugin_menu_order = std::fs::read_to_string(prefs_path.with_file_name("plugin-order.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
        .unwrap_or_default();
    app.set_plugin_menu_order(riina_ui::row_model(
        plugin_menu_order
            .into_iter()
            .map(slint::SharedString::from)
            .collect::<Vec<_>>(),
    ));
    let LoadedPreferences {
        preferences: mut prefs,
        recovery,
    } = loaded;
    if use_system_services
        && let Err(error) = crate::online_subtitles_credentials::restore_preferences(&mut prefs)
    {
        crate::diagnostics::report(app, format!("OpenSubtitles credential storage: {error}"));
    }
    let audio_equalizer = Rc::new(Equalizer::new(app, prefs.audio_equalizer.clone()));
    let history = LoadedHistory::load(app, prefs_path);
    PreparedSettings {
        prefs,
        recovery,
        audio_equalizer,
        history,
    }
}

pub(super) fn options_for_session(
    app: &PlayerWindow,
    prefs: &Preferences,
    prefs_path: &Path,
    launch_options: EngineOptions,
) -> std::io::Result<StartupOptions> {
    let watch_later_directory = prefs_path.with_file_name("watch-later");
    std::fs::create_dir_all(&watch_later_directory)?;
    let ytdl_plugin_active = crate::plugin_host::is_enabled_plugin(prefs_path, "io.iina.ytdl");
    app.player_preferences()
        .set_network_ytdl_plugin_active(ytdl_plugin_active);
    let advanced_options = crate::advanced_preferences::engine_options(&prefs.advanced, prefs_path)
        .map(|mut options| {
            options.extend(launch_options);
            options
        });
    let color_output = crate::platform::video_materials::color_output(app, prefs.hdr_enabled);
    let configured_device = advanced_options.as_ref().is_ok_and(|options| {
        options
            .iter()
            .any(|(name, value)| name == "audio-device" || (name == "config" && value == "yes"))
    });
    let mut mpv = engine_options(
        prefs,
        &watch_later_directory,
        OptionsFlags {
            ytdl_plugin_active,
            platform_manages_icc: crate::platform::capabilities().manages_icc_profiles,
            color_output,
        },
        advanced_options,
    )
    .map_err(std::io::Error::other)?;
    let preferred_audio_device = (!configured_device && prefs.audio.device != "auto")
        .then_some(())
        .and_then(|()| {
            mpv.retain(|(name, _)| name != "audio-device");
            let driver = mpv.iter().rev().find(|(name, _)| name == "ao");
            let device = driver
                .and_then(|(_, driver)| {
                    riina_core::audio_preferences::device_alias(&prefs.audio.device, driver)
                })
                .unwrap_or_else(|| prefs.audio.device.clone());
            (driver.is_none_or(|(_, name)| name != prefs.audio.driver.native_value())
                || prefs.audio.driver.accepts_device(&device))
            .then_some(device)
        });
    Ok(StartupOptions {
        mpv,
        preferred_audio_device,
        color_output,
        reads_one_file: false,
    })
}

pub(super) struct OptionsFlags {
    pub(super) ytdl_plugin_active: bool,
    pub(super) platform_manages_icc: bool,
    pub(super) color_output: ColorOutput,
}

/// Why the startup options for the playback engine could not be built.
#[derive(Debug)]
pub(super) enum EngineOptionsError {
    /// A saved preference has no valid engine option.
    Preference(riina_core::PreferenceError),
    /// A saved player property could not be planned as a command.
    Plan(riina_core::CommandError),
    /// A planned startup property was not a plain setter.
    NotSetter,
    /// The advanced options were rejected.
    Advanced(crate::preferences::model::SectionError),
}

impl std::fmt::Display for EngineOptionsError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Preference(error) => error.fmt(formatter),
            Self::Plan(error) => error.fmt(formatter),
            Self::NotSetter => formatter.write_str("Expected a property setter for player startup"),
            Self::Advanced(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for EngineOptionsError {}

impl From<riina_core::PreferenceError> for EngineOptionsError {
    fn from(error: riina_core::PreferenceError) -> Self {
        Self::Preference(error)
    }
}

impl From<crate::preferences::model::SectionError> for EngineOptionsError {
    fn from(error: crate::preferences::model::SectionError) -> Self {
        Self::Advanced(error)
    }
}

pub(super) fn engine_options(
    prefs: &Preferences,
    watch_later_directory: &Path,
    flags: OptionsFlags,
    advanced_options: Result<EngineOptions, crate::preferences::model::SectionError>,
) -> Result<EngineOptions, EngineOptionsError> {
    let mut network_online_videos = prefs.network_online_videos.clone();
    if flags.ytdl_plugin_active {
        network_online_videos.enabled = false;
    }
    let mut engine_options = resume_engine_options(
        watch_later_directory,
        prefs.resume_last_position,
        &prefs.network,
        &prefs.network_cache,
        &network_online_videos,
    )?;
    engine_options.push((
        "keep-open".into(),
        riina_core::playlist_end_policy(riina_core::PlaylistEnd {
            keep_open_on_file_end: prefs.keep_open_on_file_end,
            auto_play_next: prefs.playlist_auto_play_next,
        })
        .into(),
    ));
    engine_options.extend(prefs.audio.engine_options()?);
    engine_options.push(("vd-lavc-threads".into(), prefs.video_threads.to_string()));
    engine_options.extend(player_property_defaults(prefs)?);
    engine_options.extend(prefs.hdr_tone_mapping.engine_options()?);
    engine_options.extend(flags.color_output.engine_options());
    if flags.platform_manages_icc {
        engine_options.retain(|(name, _)| name != "icc-profile-auto");
        engine_options.push(("icc-profile-auto".into(), "no".into()));
    }
    engine_options.extend(advanced_options?);
    // Playback power is app-wide, including sessions without a native video output.
    engine_options.push(("stop-screensaver".into(), "no".into()));
    Ok(engine_options)
}

pub(super) fn resume_engine_options(
    watch_later_directory: &std::path::Path,
    resume_last_position: bool,
    network: &riina_core::network_preferences::Connection,
    network_cache: &riina_core::network_preferences::Cache,
    network_online_videos: &riina_core::network_preferences::OnlineVideos,
) -> Result<Vec<(String, String)>, EngineOptionsError> {
    let enabled = if resume_last_position { "yes" } else { "no" }.to_owned();
    let mut options = vec![
        (
            "watch-later-directory".into(),
            watch_later_directory.to_string_lossy().into_owned(),
        ),
        ("save-position-on-quit".into(), enabled.clone()),
        ("resume-playback".into(), enabled),
    ];
    // Riina discovers linked subtitles. An explicit advanced option can override this default.
    options.push(("sub-auto".into(), "no".into()));
    options.extend(network.engine_options()?);
    options.extend(network_cache.engine_options()?);
    options.extend(network_online_videos.engine_options()?);
    Ok(options)
}

fn player_property_defaults(prefs: &Preferences) -> Result<EngineOptions, EngineOptionsError> {
    use riina_core::subtitle_controls::SubtitleLane;

    let commands = [
        Command::HardwareDecoding(prefs.hardware_decoder),
        Command::SubtitleAssOverride {
            lane: SubtitleLane::Primary,
            level: prefs.subtitle_ass_override,
        },
        Command::SubtitleAssOverride {
            lane: SubtitleLane::Secondary,
            level: prefs.secondary_subtitle_ass_override,
        },
        Command::SubtitleFont(prefs.subtitle_font.clone()),
        Command::SubtitleFontSize(prefs.subtitle_font_size),
    ]
    .into_iter()
    .chain(crate::subtitle_preferences::commands(
        prefs.subtitle_text_style,
    ))
    .chain(prefs.subtitle_position.commands())
    .chain(prefs.subtitle_other.commands());

    // Reuse the live setters' native values, before applying advanced and launch options.
    let state = riina_core::Playback::default();
    let mut options = Vec::new();
    for command in commands {
        let plan = command.plan(&state).map_err(EngineOptionsError::Plan)?;
        for arguments in plan.commands {
            let Ok([verb, name, value]) = <[String; 3]>::try_from(arguments) else {
                return Err(EngineOptionsError::NotSetter);
            };
            if verb != "set" {
                return Err(EngineOptionsError::NotSetter);
            }
            options.push((name, value));
        }
    }
    Ok(options)
}

/// The saved player state restored as soon as the engine starts.
pub(super) struct PlayerRestore<'a> {
    pub(super) prefs: &'a Preferences,
    pub(super) audio_equalizer: &'a Equalizer,
    pub(super) launch_pause: Option<bool>,
}

pub(super) fn apply_player_preferences(
    command_sender: &CommandSender,
    prefs: &Preferences,
    audio_equalizer: &Equalizer,
    launch_pause: Option<bool>,
) -> std::io::Result<()> {
    audio_equalizer
        .restore(command_sender)
        .map_err(std::io::Error::other)?;
    command_sender
        .send(Command::SetVolumeBoost(prefs.volume_boost))
        .map_err(std::io::Error::other)?;
    command_sender
        .send(Command::SetPauseWhenOpen(
            launch_pause.unwrap_or(prefs.pause_when_open),
        ))
        .map_err(std::io::Error::other)
}

pub(super) fn install_toolbar_order(app: &PlayerWindow) {
    bind!(window(app), app, on_toolbar_settings_changed, [], |app| {
        crate::osc_preferences::refresh_visible_order(&app);
    });
    crate::osc_preferences::refresh_visible_order(app);
}

#[derive(Default)]
pub(crate) struct InitialMedia {
    pub(crate) files: Vec<std::ffi::OsString>,
    pub(crate) stream: Option<crate::auxiliary_windows::open_url::PendingStream>,
    pub(crate) resume_position: Option<f64>,
    pub(crate) explicit_playlist: bool,
    pub(crate) managed: Option<Arc<crate::plugins::plugin_players::Ticket>>,
    pub(crate) launch: crate::startup_arguments::LaunchOptions,
}

impl InitialMedia {
    pub(crate) fn for_window_selection(
        paths: &ModelRc<SharedString>,
        position: f32,
        explicit_playlist: bool,
    ) -> Self {
        Self {
            files: paths.iter().map(|path| path.as_str().into()).collect(),
            resume_position: (position.is_finite() && position >= 0.0)
                .then_some(f64::from(position)),
            explicit_playlist,
            ..Self::default()
        }
    }

    pub(crate) fn requests_playback(&self) -> bool {
        !self.files.is_empty() || self.stream.is_some() || self.launch.stdin
    }

    pub(crate) fn can_use_open_engine(&self) -> bool {
        self.requests_playback() && self.reusable_engine()
    }

    fn reusable_engine(&self) -> bool {
        self.managed.is_none() && self.launch == crate::startup_arguments::LaunchOptions::default()
    }

    pub(crate) fn opening_reference(&self) -> Option<&str> {
        if self.managed.is_some() || self.launch.shuffle || self.launch.stdin {
            return None;
        }
        if let Some(stream) = &self.stream {
            return stream.public_address();
        }
        let [file] = self.files.as_slice() else {
            return None;
        };
        file.to_str()
    }

    fn external_stream_input(&self) -> Option<&str> {
        if self.explicit_playlist
            || self.launch.shuffle
            || self.launch.stdin
            || self.managed.is_some()
        {
            return None;
        }
        let [file] = self.files.as_slice() else {
            return None;
        };
        let address = file.to_str()?;
        riina_core::media_reference::is_network_url_candidate(address).then_some(address)
    }

    pub(super) fn startup_context<'a>(
        &'a self,
        application: &'a super::ApplicationServices,
    ) -> StartupContext<'a> {
        StartupContext {
            application,
            managed: self.managed.as_ref(),
            launch_options: &self.launch.engine,
        }
    }

    pub(crate) fn for_plugin(ticket: Arc<crate::plugins::plugin_players::Ticket>) -> Self {
        let files = ticket
            .options
            .source
            .iter()
            .map(std::ffi::OsString::from)
            .collect();
        Self {
            files,
            managed: Some(ticket),
            ..Self::default()
        }
    }
}

pub(super) struct InitialOpen {
    pub(super) media: InitialMedia,
    pub(super) playback: crate::PlaybackStore,
    pub(super) plugins: Option<PluginHostHandle>,
    pub(super) observer: super::observer_state::ObserverId,
}

impl InitialOpen {
    pub(super) fn open(self, app: &PlayerWindow, sender: CommandSender) {
        if !self.media.requests_playback() {
            return;
        }
        let Self {
            media,
            plugins,
            observer,
            ..
        } = self;
        let presents_window = media.external_stream_input().is_some();
        let open = move |app: &PlayerWindow| open_initial_media(app, media, sender, observer);
        if plugins.is_none() && !presents_window {
            open(app);
            return;
        }

        let player = app.as_weak();
        let generation = app.get_media_request_generation();
        let when_ready = move || {
            // Showing a separate progress window must run outside the render callback.
            let _ = player.upgrade_in_event_loop(move |app| {
                if app.get_media_request_generation() == generation {
                    open(&app);
                }
            });
        };
        if let Some(plugins) = plugins {
            plugins.after_initial_plugins(when_ready);
        } else {
            when_ready();
        }
    }
}

pub(super) fn open_initial_media(
    app: &PlayerWindow,
    mut media: InitialMedia,
    sender: CommandSender,
    observer: super::observer_state::ObserverId,
) {
    let previous_request = app.get_media_request_generation();
    let presentation = media.launch.presentation;
    if let Some(stream) = media.stream.take() {
        stream.start(app, &sender);
    } else if media.launch.stdin {
        crate::media_open::startup_stdin(app, &sender);
    } else if let Some(address) = media
        .external_stream_input()
        .and_then(riina_core::stream_address::explicit_stream_url)
        && let Some(open_url) = observer.open_url()
    {
        if let Err(error) =
            open_url.open_initial_stream(app, &sender, &address, media.resume_position)
        {
            crate::diagnostics::report(app, error.to_string());
        }
    } else {
        crate::media_open::startup_at(app, media, sender, observer);
    }
    let request = app.get_media_request_generation();
    if let Some(presentation) = presentation
        && request != previous_request
        && let Some(observer) = observer.lookup()
    {
        #[cfg(debug_assertions)]
        crate::diagnostics::log_args(
            crate::diagnostics::Level::Debug,
            "launch",
            format_args!("Queued {presentation:?} for initial playback request {request}"),
        );
        observer
            .borrow_mut()
            .queue_startup_presentation(request, presentation);
    }
}

pub(super) fn activate_output(
    app: &PlayerWindow,
    native_presentation: bool,
    player: Option<&Player>,
    command_sender: &CommandSender,
    volume: f64,
    opening: InitialOpen,
    picture_in_picture: &crate::platform::PictureInPictureSession,
) -> Result<(), Box<dyn std::error::Error>> {
    use super::idle_media::Availability;
    if opening.media.managed.is_none() {
        opening
            .observer
            .bind_idle_close(app, opening.playback.clone(), command_sender.clone());
    }
    if opening.media.reusable_engine() {
        let available = if opening.media.requests_playback() {
            Availability::Unavailable
        } else {
            Availability::Unused
        };
        opening.observer.enable_idle_media(available);
    }
    crate::fullscreen_info::connect(app);
    // The shared renderer can defer its first load until the window draws.
    opening
        .observer
        .prepare_open(opening.media.opening_reference());
    if native_presentation {
        app.set_engine_ready(true);
        command_sender
            .send(Command::RestoreVolume(volume))
            .map_err(std::io::Error::other)?;
        opening.open(app, command_sender.clone());
    } else if let Some(player) = player {
        super::rendering::install(
            app,
            player,
            opening,
            volume,
            picture_in_picture.render_extras(),
        )?;
    }
    Ok(())
}

pub(super) fn initial_volume(
    prefs: &Preferences,
    requested: Option<f64>,
    recent: Option<f64>,
) -> f64 {
    let profile_volume = if prefs.audio.initial_volume_enabled {
        f64::from(prefs.audio.initial_volume)
    } else {
        recent.unwrap_or(prefs.volume)
    };
    requested
        .unwrap_or(profile_volume)
        .clamp(0.0, prefs.volume_limit())
}

pub(super) struct SessionRecents {
    pub(super) activity: Rc<RecentActivity>,
    pub(super) resume_revision: Rc<Cell<u64>>,
}

pub(super) struct PreparedStartup {
    pub(super) observation: observation_dispatch::PreparedObservation,
    pub(super) engine_options: StartupOptions,
    pub(super) session: PreparedSession,
}

pub(super) struct PreparedSession {
    pub(super) filters: Rc<crate::video_filter_window::Profile>,
    pub(super) projection: initial_projection::SessionProjection,
    pub(super) history: Tracking,
    pub(super) recent: SessionRecents,
    pub(super) plugin_ui: plugins::InstalledPluginUi,
    pub(super) plugin_host_handle: Option<PluginHostHandle>,
    pub(super) plugin_host: Option<PluginHost>,
    pub(super) audio_equalizer: Rc<Equalizer>,
    pub(super) recovery: Option<Recovery>,
    pub(super) prefs: Preferences,
    pub(super) prefs_path: PathBuf,
    pub(super) picture_in_picture: platform::PictureInPictureSession,
}

pub(super) struct StartupContext<'a> {
    pub(super) application: &'a super::ApplicationServices,
    pub(super) managed: Option<&'a Arc<crate::plugins::plugin_players::Ticket>>,
    pub(super) launch_options: &'a [(String, String)],
}

pub(super) fn prepare(
    app: &PlayerWindow,
    native: Option<&platform::NativePresentation>,
    welcome: Option<&WelcomeWindow>,
    engine_start: &EngineStart,
    loaded: LoadedPreferences,
    media_geometry: MediaGeometry,
    startup: StartupContext<'_>,
) -> Result<PreparedStartup, Box<dyn std::error::Error>> {
    let picture_in_picture = platform::PictureInPictureSession::new(app);
    let prefs_path = engine_start.preferences_path()?;
    let use_system_services = engine_start.uses_system_services();
    let PreparedSettings {
        prefs,
        recovery,
        audio_equalizer,
        history,
    } = prepare_settings(app, &prefs_path, loaded, use_system_services);
    let filters = startup.application.filters.profile(&prefs_path, &prefs);
    if let Some(ticket) = startup.managed {
        app.controls_state()
            .set_plugin_ui_disabled(ticket.options.disable_ui);
    }
    let activity =
        startup
            .application
            .recents
            .for_profile(&prefs_path, &prefs, use_system_services);
    let resume_revision = activity.revision();
    let recent_documents = lock(activity.documents()).clone();
    let plugin_host = match startup
        .application
        .plugins
        .host(&prefs_path)
        .and_then(|global| {
            PluginHost::prepare_for_application(
                &prefs_path,
                &recent_documents,
                history.entries(),
                global,
                startup.managed.cloned(),
            )
            .map_err(String::from)
        }) {
        Ok(host) => Some(host),
        Err(error) => {
            crate::diagnostics::notice(app, error);
            None
        }
    };
    let plugin_host_handle = plugin_host.as_ref().map(PluginHost::handle);
    live_text::initialize(app, &prefs, use_system_services);
    hdr_output::initialize_display(app, &prefs, native);
    let recent = SessionRecents {
        resume_revision: Rc::new(Cell::new(resume_revision)),
        activity,
    };
    let history = history.start_tracking(
        &prefs_path,
        &prefs,
        recent.activity.documents().clone(),
        crate::platform::language::TrackLabels::from_ui(app.global::<riina_ui::TrackText>()),
    );
    history.install_recording_action(app);
    recent
        .activity
        .bind_history(&startup.application.history, &history.state);
    let mut engine_options =
        options_for_session(app, &prefs, &prefs_path, startup.launch_options.to_vec())?;
    if native.is_some() {
        super::renderer_cache::keep(&mut engine_options.mpv, &prefs_path);
    }
    if native.is_some() && prefs.force_dedicated_gpu {
        platform::video_adapter::prefer_high_performance(&mut engine_options);
    }
    let projection = initial_projection::install_session(app, &prefs, &prefs_path, native);
    if let Some(welcome) = welcome {
        welcome.set_app_version(env!("CARGO_PKG_VERSION").into());
    }
    recent.activity.attach(app, welcome);
    let observation = observation_dispatch::prepare_observation(
        app,
        observation_dispatch::Inputs {
            prefs: &prefs,
            media_geometry,
            native_presentation: native.is_some(),
            reported_playback: projection.latest_playback.clone(),
            history: history.observe(plugin_host_handle.clone()),
            saved_video_filters: filters.settings(crate::video_filter_window::Kind::Video),
            saved_audio_filters: filters.settings(crate::video_filter_window::Kind::Audio),
            audio_equalizer: audio_equalizer.clone(),
            picture_in_picture_state_dirty: picture_in_picture.notification_flag(),
            managed_visibility: startup
                .managed
                .filter(|ticket| ticket.is_waiting_for_media())
                .map(|ticket| observation_dispatch::ManagedVisibility {
                    ticket: ticket.clone(),
                    native: native.map(platform::NativePresentation::host),
                }),
        },
    );
    let plugin_ui = plugins::install(
        app,
        native,
        plugin_host_handle.clone(),
        &startup.application.plugins,
        projection.latest_playback.clone(),
        observation.feedback_video_osd.clone(),
    );
    Ok(PreparedStartup {
        observation,
        engine_options,
        session: PreparedSession {
            filters,
            projection,
            history,
            recent,
            plugin_ui,
            plugin_host_handle,
            plugin_host,
            audio_equalizer,
            recovery,
            prefs,
            prefs_path,
            picture_in_picture,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_reuse_requires_playback_and_default_startup_options() {
        let mut media = InitialMedia::default();
        assert!(!media.can_use_open_engine());

        media.files = vec!["clip.mkv".into()];
        media.resume_position = Some(3.5);
        media.explicit_playlist = true;
        assert!(media.can_use_open_engine());

        media.launch.engine.push(("speed".into(), "1.5".into()));
        assert!(!media.can_use_open_engine());
        media.launch.engine.clear();
        media.launch.presentation = Some(crate::startup_arguments::Presentation::Fullscreen);
        assert!(!media.can_use_open_engine());
    }

    #[test]
    fn initial_volume_uses_the_profile_or_explicit_override_with_the_active_cap() {
        let mut prefs = Preferences {
            volume: 46.0,
            ..Preferences::default()
        };
        assert_eq!(initial_volume(&prefs, None, None), 46.0);
        assert_eq!(initial_volume(&prefs, None, Some(52.0)), 52.0);
        prefs.audio.initial_volume_enabled = true;
        prefs.audio.initial_volume = 65;
        assert_eq!(initial_volume(&prefs, None, Some(52.0)), 65.0);
        assert_eq!(initial_volume(&prefs, Some(24.0), Some(52.0)), 24.0);
        prefs.audio.initial_volume = 235;
        assert_eq!(initial_volume(&prefs, None, None), 100.0);
        prefs.volume_boost = true;
        assert_eq!(initial_volume(&prefs, None, None), 200.0);
        assert_eq!(initial_volume(&prefs, Some(160.0), None), 160.0);
    }
}
