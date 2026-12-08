//! Install playback-powered windows and retain each feature's session resources.
use super::{
    catalog::playlist,
    discovery, fullscreen,
    history_session::Tracking,
    input, live_text,
    playlist_subtitles::{self, Assignments},
    thumbnail_actions, transitions,
};
use crate::{
    PlaybackStore, PlayerWindow, platform,
    playback_history_window::{ApplicationHistory, player_is_non_idle},
    plugin_host::PluginHostHandle,
};
use riina_core::{Playback, sync::lock};
use riina_mpv::CommandSender;
use std::{
    path::Path,
    rc::{Rc, Weak},
    sync::{Arc, atomic::AtomicU64},
};

pub(super) struct PlaybackFeatures {
    pub(super) fullscreen: Rc<fullscreen::Controller>,
    pub(super) display_blackout: Rc<platform::display_blackout::Session>,
    _online_subtitles_window: crate::open_subtitles::SearchWindowGuard,
    _playback_history_window: crate::playback_history_window::Registration,
    _filter_target: crate::video_filter_window::Registration,
    _file_drop_timer: Rc<slint::Timer>,
    _player_window_focus: input::PlayerWindowFocusRegistration,
}

pub(super) struct PlaybackTimers {
    thumbnail: Rc<crate::repeating_timer::RepeatingTimer>,
    discovery: Rc<slint::Timer>,
    transition: Option<transitions::TransitionTimer>,
    video_materials: platform::video_materials::Monitor,
    history_window: Weak<ApplicationHistory>,
    pub(super) playlist: playlist::MetadataRefresh,
    previous: Arc<Playback>,
}

impl PlaybackTimers {
    pub(super) fn observe(&mut self, app: &PlayerWindow, state: &Arc<Playback>) {
        if crate::thumbnail_preview::playback_selection_changed(&self.previous, state) {
            wake_timer(&self.thumbnail);
        }
        if let Some(transition) = &self.transition {
            transition.observe(state);
        }
        if self.previous.phase != state.phase
            || self.previous.generation != state.generation
            || self.previous.folder_discovery_allowed != state.folder_discovery_allowed
            || !self.previous.playlist.same_snapshot(&state.playlist)
            || !Arc::ptr_eq(&self.previous.tracks, &state.tracks)
        {
            wake_timer(&self.discovery);
        }
        self.video_materials.observe(app, state);
        if player_is_non_idle(&self.previous) != player_is_non_idle(state)
            && let Some(history) = self.history_window.upgrade()
        {
            history.refresh_player_activity();
        }
        if self.previous.ignore_path_in_watch_later_config
            != state.ignore_path_in_watch_later_config
        {
            app.invoke_refresh_playlist_metadata();
        }
        self.previous.clone_from(state);
    }
}

pub(super) struct Installed {
    pub(super) guards: PlaybackFeatures,
    pub(super) timers: PlaybackTimers,
    pub(super) live_text_timer: Option<Rc<slint::Timer>>,
    pub(super) scroll_monitor: platform::PlayerScrollMonitor,
    pub(super) seek_gestures: Rc<input::SeekGestures>,
    pub(super) subtitle_assignments: Assignments,
    pub(super) timeline_samples: platform::player_thumbnails::Samples,
}

pub(super) struct Inputs<'a> {
    pub(super) native: Option<&'a platform::NativePresentation>,
    pub(super) display: crate::player::surface::PlayerDisplay,
    pub(super) commands: &'a CommandSender,
    pub(super) playback: &'a PlaybackStore,
    pub(super) prefs_path: &'a Path,
    pub(super) history: &'a Tracking,
    pub(super) history_window: &'a Rc<ApplicationHistory>,
    pub(super) plugin_host: Option<&'a PluginHostHandle>,
    pub(super) plugin_ui: &'a super::plugins::InstalledPluginUi,
    pub(super) filters: &'a Rc<crate::video_filter_window::Profile>,
    pub(super) crop_editor: &'a crate::crop_editor::Editor,
    pub(super) automatic_music: &'a Rc<crate::automatic_music_mode::Controller>,
    pub(super) transition_release_generation: &'a Arc<AtomicU64>,
    pub(super) picture_in_picture: &'a platform::PictureInPictureSession,
    pub(super) system_media: &'a platform::SystemMediaSession,
    pub(super) capture_transition_first: bool,
    pub(super) resize_filter: Option<crate::window_aspect::WindowEventFilter>,
}

pub(super) fn install(app: &PlayerWindow, inputs: Inputs<'_>) -> Installed {
    let Inputs {
        native,
        display,
        commands,
        playback,
        prefs_path,
        history,
        history_window,
        plugin_host,
        plugin_ui,
        filters,
        crop_editor,
        automatic_music,
        transition_release_generation,
        picture_in_picture,
        system_media,
        capture_transition_first,
        resize_filter,
    } = inputs;
    super::lifecycle::install_pause_on_minimize(
        app,
        native.map(platform::NativePresentation::host),
        playback.clone(),
        commands.clone(),
    );
    let (history_archive, history_sync) =
        history.window_context(prefs_path, plugin_host.cloned(), playback.clone());
    let playback_history_window = history_window.install(
        app,
        commands.clone(),
        history_archive,
        history_sync,
        display,
        playback.clone(),
    );
    let filter_target = crate::video_filter_window::install(
        app,
        playback.clone(),
        commands.clone(),
        filters,
        history_window,
    );
    let folder_series = crate::playlist_metadata::series::Cache::default();
    let playlist_metadata = playlist::install_metadata_refresh(
        app,
        playback.clone(),
        prefs_path,
        folder_series.clone(),
    );
    *lock(&plugin_ui.plugin_command_sender) = Some(commands.clone());
    let SubtitleFeatures {
        online_subtitles_window,
        subtitle_priority_timer,
        subtitle_assignments,
    } = install_subtitles(app, native, commands, playback, plugin_host, folder_series);
    picture_in_picture.bind(app, commands, playback);
    let display_blackout =
        platform::display_blackout::install(app, native.map(platform::NativePresentation::host));
    let fullscreen = fullscreen::install(
        app,
        native.map(platform::NativePresentation::host),
        automatic_music,
    );
    let input::InstalledInput {
        file_drop_timer,
        player_window_focus,
        scroll_monitor,
        seek_gestures,
    } = input::install(
        app,
        commands,
        playback.clone(),
        resize_filter,
        fullscreen.clone(),
        native.map(platform::NativePresentation::host),
        plugin_ui.pointer.clone(),
    );
    crop_editor.install(app, commands.clone(), seek_gestures.clone());
    let thumbnail_preview = thumbnail_actions::install(app, playback, plugin_host.cloned());
    system_media.bind_timeline_samples(&thumbnail_preview.timeline_samples);
    let (transition_frame_timer, navigation_capture) = transitions::install(
        capture_transition_first,
        native,
        commands,
        playback,
        transition_release_generation,
    );
    if let Some(capture) = navigation_capture {
        crate::player::playlist_edits::install_capture(app, capture);
    }
    let video_materials =
        platform::video_materials::Monitor::install(app, native, commands, playback);
    system_media.bind(commands);
    live_text::install_actions(app, prefs_path);
    super::startup::install_toolbar_order(app);
    let live_text_timer = live_text::install(app, commands.clone(), playback.clone());
    Installed {
        guards: PlaybackFeatures {
            fullscreen,
            display_blackout,
            _online_subtitles_window: online_subtitles_window,
            _playback_history_window: playback_history_window,
            _filter_target: filter_target,
            _file_drop_timer: file_drop_timer,
            _player_window_focus: player_window_focus,
        },
        timers: PlaybackTimers {
            thumbnail: thumbnail_preview.timer,
            discovery: subtitle_priority_timer,
            transition: transition_frame_timer,
            video_materials,
            history_window: Rc::downgrade(history_window),
            playlist: playlist_metadata,
            previous: Arc::default(),
        },
        live_text_timer,
        scroll_monitor,
        seek_gestures,
        subtitle_assignments,
        timeline_samples: thumbnail_preview.timeline_samples,
    }
}

struct SubtitleFeatures {
    online_subtitles_window: crate::open_subtitles::SearchWindowGuard,
    subtitle_priority_timer: Rc<slint::Timer>,
    subtitle_assignments: Assignments,
}

fn install_subtitles(
    app: &PlayerWindow,
    native: Option<&platform::NativePresentation>,
    commands: &CommandSender,
    playback: &PlaybackStore,
    plugin_host: Option<&PluginHostHandle>,
    folder_series: crate::playlist_metadata::series::Cache,
) -> SubtitleFeatures {
    let subtitle_discovery_ready = Arc::new(crate::subtitle_discovery::Readiness::default());
    super::subtitle_menu::install(app, commands, playback);
    let subtitle_assignments = Assignments::default();
    playlist_subtitles::install(
        app,
        &subtitle_assignments,
        playback,
        native.map(platform::NativePresentation::host),
    );
    let online_subtitles_window = crate::open_subtitles::connect_player(
        app,
        commands.clone(),
        playback.clone(),
        subtitle_discovery_ready.clone(),
        plugin_host.cloned(),
    );
    let subtitle_priority_timer = discovery::install(
        app,
        commands,
        playback.clone(),
        subtitle_discovery_ready,
        subtitle_assignments.clone(),
        folder_series,
    );
    SubtitleFeatures {
        online_subtitles_window,
        subtitle_priority_timer,
        subtitle_assignments,
    }
}

pub(super) fn wake_timer(timer: &slint::Timer) {
    if !timer.running() {
        timer.restart();
    }
}
