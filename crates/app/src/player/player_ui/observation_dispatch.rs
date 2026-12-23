//! Keep engine notifications and window projection separate from session composition.
use super::{
    audio_equalizer::Equalizer,
    observations::{UiUpdateResources, update_ui},
    observer_state::{ObserverId, ObserverRegistration, StartupPresentation, UiObserverState},
    playback_mailbox::{Delivery, Mailbox},
};
use crate::{
    NativeVideoHost, PlaybackStore, PlayerWindow,
    background::CoalescedUiCallback,
    crop_editor::Editor,
    opening_fullscreen::{OpeningFullscreen, OpeningWindow},
    playback_history::PlaybackHistoryState,
    plugin_files::PluginPlayerFileContext,
    plugin_host::PluginHostHandle,
    plugins::plugin_players::Ticket,
    screenshot_output::{Scratch, presentation::Output},
    video_osd::VideoOsd,
    window_aspect::MediaGeometry,
};
use riina_core::{Phase, Playback, Preferences, RecentMedia, sync::lock, video_filters};
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

pub(super) struct Inputs<'a> {
    pub(super) prefs: &'a Preferences,
    pub(super) media_geometry: MediaGeometry,
    pub(super) native_presentation: bool,
    pub(super) reported_playback: PlaybackStore,
    pub(super) history: HistoryObservation,
    pub(super) saved_video_filters: Arc<Mutex<video_filters::Settings>>,
    pub(super) saved_audio_filters: Arc<Mutex<video_filters::Settings>>,
    pub(super) audio_equalizer: Rc<Equalizer>,
    pub(super) picture_in_picture_state_dirty: Option<Arc<AtomicBool>>,
    pub(super) managed_visibility: Option<ManagedVisibility>,
}

pub(super) struct PreparedObservation {
    pub(super) automatic_music: Rc<crate::automatic_music_mode::Controller>,
    pub(super) notification: PlaybackNotification,
    pub(super) crop_editor: Editor,
    pub(super) observer_state: ObserverRegistration,
    pub(super) feedback_video_osd: Rc<RefCell<VideoOsd>>,
    pub(super) screenshot_scratch: Arc<Scratch>,
    pub(super) transition_release_generation: Arc<AtomicU64>,
}

pub(super) fn prepare_observation(app: &PlayerWindow, inputs: Inputs<'_>) -> PreparedObservation {
    let Inputs {
        prefs,
        media_geometry,
        native_presentation,
        reported_playback,
        history,
        saved_video_filters,
        saved_audio_filters,
        audio_equalizer,
        picture_in_picture_state_dirty,
        managed_visibility,
    } = inputs;
    let app_weak = app.as_weak();
    // Only one pending state snapshot is retained; a decoder can produce updates
    // faster than the UI consumes them without growing the application event queue.
    // State and capture completions share one handoff. A newer completion must
    // never be cleaned up while an older snapshot is still being rendered.
    let latest = Arc::new(Mailbox::default());
    let transition_overlay = Arc::new(AtomicU64::new(u64::MAX));
    let transition_release_generation = Arc::new(AtomicU64::new(u64::MAX));
    let notify_transition_overlay = transition_overlay.clone();
    let notify_transition_release_generation = transition_release_generation.clone();
    let automatic_music =
        crate::automatic_music_mode::Controller::install(app, prefs.auto_switch_to_music_mode);
    if !native_presentation {
        super::music_mode::install_window_resize(app);
    }
    let crop_editor = Editor::default();
    let observed_crop_editor = crop_editor.clone();
    let mut video_osd = VideoOsd::new(
        crate::video_osd::OsdSuppression {
            speed: prefs.disable_osd_speed,
            pause_resume: prefs.disable_osd_pause_resume,
            ..Default::default()
        },
        history.track_labels.clone(),
    );
    video_osd.set_volume_limit(prefs.volume_limit());
    let observer_state = UiObserverState::new(
        video_osd,
        media_geometry,
        automatic_music.clone(),
        audio_equalizer,
    );
    let feedback_video_osd = observer_state.video.clone();
    let observer_state = ObserverRegistration::new(app, observer_state);
    let observer_id = observer_state.id();
    let screenshot_scratch = Arc::new(Scratch::default());
    let screenshot_output = Arc::new(Output::new(
        app,
        reported_playback.clone(),
        screenshot_scratch.clone(),
    ));
    let opening_fullscreen = Arc::new(std::sync::Mutex::new(OpeningFullscreen::default()));
    let notification = PlaybackNotification {
        reported_playback,
        delivery_callback: CoalescedUiCallback::default(),
        latest,
        history,
        delivery: WindowDelivery {
            app: app_weak,
            observer_id,
            crop_editor: observed_crop_editor,
            saved_video_filters,
            saved_audio_filters,
            opening_fullscreen,
            transition_overlay: notify_transition_overlay,
            transition_release_generation: notify_transition_release_generation,
            managed_visibility,
            screenshot_output,
        },
        picture_in_picture_state_dirty,
    };
    PreparedObservation {
        notification,
        automatic_music,
        crop_editor,
        observer_state,
        feedback_video_osd,
        screenshot_scratch,
        transition_release_generation,
    }
}

pub(super) struct PlaybackNotification {
    reported_playback: PlaybackStore,
    delivery_callback: CoalescedUiCallback,
    latest: Arc<Mailbox>,
    history: HistoryObservation,
    delivery: WindowDelivery,
    picture_in_picture_state_dirty: Option<Arc<AtomicBool>>,
}

impl PlaybackNotification {
    pub(super) fn publish(&self, state: Arc<Playback>) {
        *lock(&self.reported_playback) = state.clone();
        self.history.publish(&self.delivery.app, &state);
        if let Some(changed) = &self.picture_in_picture_state_dirty {
            changed.store(true, Ordering::Release);
        }

        self.latest.publish(state);
        self.delivery_callback.post(|| {
            let latest = self.latest.clone();
            let window = self.delivery.clone();
            move || window.deliver(&latest)
        });
    }
}

pub(super) struct HistoryObservation {
    pub(super) recent_documents: Arc<Mutex<Vec<RecentMedia>>>,
    pub(super) history: Arc<Mutex<PlaybackHistoryState>>,
    pub(super) record_history: Arc<AtomicBool>,
    pub(super) session_id: u64,
    pub(super) plugin: Option<PluginHostHandle>,
    pub(super) plugin_lists: crate::plugin_snapshot::PluginLists,
    pub(super) last_plugin_context: Mutex<PluginPlayerFileContext>,
    pub(super) watch_later_directory: PathBuf,
    pub(super) watch_later_revision: AtomicU64,
    pub(super) track_labels: crate::platform::language::TrackLabels,
}

impl HistoryObservation {
    fn publish(&self, app: &slint::Weak<PlayerWindow>, state: &Playback) {
        let (plugin_context, history_error) = crate::plugin_snapshot::observe_playback(
            state,
            &self.recent_documents,
            &self.history,
            crate::plugin_snapshot::ObservedSession {
                session_id: self.session_id,
                record_history: self.record_history.load(Ordering::Acquire),
                plugin_lists: self.plugin.as_ref().map(|_| &self.plugin_lists),
            },
            &self.track_labels,
        );
        if self
            .watch_later_revision
            .swap(state.watch_later_revision, Ordering::Relaxed)
            != state.watch_later_revision
        {
            crate::playback_history::progress::files_changed(&self.history);
            crate::playlist_metadata::resume::files_changed(&self.watch_later_directory);
        }
        if let Some(error) = history_error {
            // The result has no recipient once its window or event loop closes.
            let _ = crate::background::to_ui(app.clone(), move |app| {
                crate::diagnostics::report(
                    &app,
                    format!("Could not save playback history: {error}"),
                );
            });
        }
        if let (Some(host), Some(context)) = (&self.plugin, plugin_context) {
            let mut last_context = lock(&self.last_plugin_context);
            if *last_context != context && host.update_player_file_context(context.clone()).is_ok()
            {
                *last_context = context;
            }
        }
    }
}

impl Drop for HistoryObservation {
    fn drop(&mut self) {
        lock(&self.history).release_session(self.session_id);
    }
}

#[derive(Clone)]
pub(super) struct WindowDelivery {
    pub(super) app: slint::Weak<PlayerWindow>,
    pub(super) observer_id: ObserverId,
    pub(super) crop_editor: Editor,
    pub(super) saved_video_filters: Arc<Mutex<video_filters::Settings>>,
    pub(super) saved_audio_filters: Arc<Mutex<video_filters::Settings>>,
    pub(super) opening_fullscreen: Arc<Mutex<OpeningFullscreen>>,
    pub(super) transition_overlay: Arc<AtomicU64>,
    pub(super) transition_release_generation: Arc<AtomicU64>,
    managed_visibility: Option<ManagedVisibility>,
    // The engine callback keeps this owner alive through native destruction.
    screenshot_output: Arc<Output>,
}

#[derive(Clone)]
pub(super) struct ManagedVisibility {
    pub(super) ticket: Arc<Ticket>,
    pub(super) native: Option<slint::Weak<NativeVideoHost>>,
}

impl ManagedVisibility {
    fn reveal(&self, app: &PlayerWindow, state: &Playback) {
        // A hidden surface can delay native video output. Reveal on the first
        // media request observed by the engine, before waiting for decoded video.
        if state.generation == 0 || state.phase == Phase::Stopped || !self.ticket.reveal_for_media()
        {
            return;
        }
        if let Some(host) = self.native.as_ref().and_then(slint::Weak::upgrade) {
            host.window()
                .with_winit_window(|window| window.set_visible(true));
        }
        if let Err(error) = crate::platform::show_window(app) {
            crate::diagnostics::report(app, error.to_string());
        } else if self.native.is_none() && self.ticket.options.disable_window_animation {
            crate::platform::window_sizing::disable_plugin_window_animation(app.window());
        }
    }
}

impl WindowDelivery {
    fn deliver(&self, latest: &Mailbox) {
        if let Some(app) = self.app.upgrade()
            && let Some(observer) = self.observer_id.lookup()
            && let Some(Delivery { state, captures }) = latest.take()
        {
            if state.engine_shutdown {
                app.menu_actions().invoke_quit_riina();
                return;
            }
            if let Some(managed) = &self.managed_visibility {
                managed.reveal(&app, &state);
            }
            if let Some(volume) = observer.borrow().volume.upgrade() {
                volume.observe(state.remembered_volume);
            }
            let first_loaded = (!app.get_loaded()
                || observer.borrow().media_geometry.generation() != Some(state.generation))
                && matches!(
                    state.phase,
                    Phase::Playing | Phase::Paused | Phase::Buffering | Phase::Ended
                );
            let startup_presentation = observer.borrow_mut().startup_presentation(&app, &state);
            super::embedded_input::observe(&app, &state);
            self.crop_editor.observe(&app, &state);
            let enter_fullscreen = lock(&self.opening_fullscreen).observe(
                &state,
                OpeningWindow {
                    enabled: startup_presentation == StartupPresentation::None
                        && app.player_preferences().get_fullscreen_when_open(),
                    fullscreen: app.get_fullscreen() || app.get_entering_fullscreen(),
                    mini_player: app.music_mode_state().get_music_mode(),
                },
            );
            let previous = observer.borrow().displayed.clone();
            let resize_for_media = update_ui(
                &app,
                &state,
                UiUpdateResources {
                    saved_video_filters: &self.saved_video_filters,
                    saved_audio_filters: &self.saved_audio_filters,
                    transition_overlay: self.transition_overlay.as_ref(),
                    transition_release_generation: self.transition_release_generation.as_ref(),
                },
                &mut observer.borrow_mut(),
            );
            self.observer_id.observe_open(&state);
            let automatic_music = observer.borrow().automatic_music.clone();
            automatic_music.observe(&state);
            observer.borrow_mut().show_playlist_feedback(&app, &state);
            if let Some(timers) = &mut observer.borrow_mut().timers {
                timers.observe(&app, &state);
            }
            if resize_for_media {
                app.invoke_request_media_window_resize(
                    state.audio_status() == riina_core::music_mode::AudioStatus::Video,
                );
            }
            {
                let observer = observer.borrow();
                let video = matches!(
                    observer.window_geometry,
                    Some(super::video_window_geometry::WindowMediaGeometry::Video { .. })
                );
                observer.media_geometry.observe_scale(&app, &state, video);
            }
            if first_loaded {
                app.invoke_initial_media_loaded();
            }
            self.screenshot_output.submit(&app, captures);
            match startup_presentation {
                StartupPresentation::Ready(presentation) => {
                    apply_startup_presentation(&app, presentation);
                }
                StartupPresentation::MissingVideo => crate::diagnostics::report(
                    &app,
                    "Picture in Picture requires a loaded video".to_owned(),
                ),
                _ if enter_fullscreen => app.menu_actions().invoke_request_fullscreen(true),
                StartupPresentation::None => {
                    let controller = observer.borrow().fullscreen.upgrade();
                    if let Some(controller) = controller {
                        controller.observe_engine(&app, &state, previous.as_deref());
                    }
                }
                _ => {}
            };
            let touch_bar = observer.borrow().touch_bar.clone();
            touch_bar.observe(&app, &state);
            if self.managed_visibility.is_none() {
                self.observer_id.finalize_idle_media(&app, &state);
                self.observer_id.notify_stopped(&app, &state);
            }
        }
    }
}

pub(super) fn apply_startup_presentation(
    app: &PlayerWindow,
    presentation: crate::startup_arguments::Presentation,
) {
    use crate::startup_arguments::Presentation;
    #[cfg(debug_assertions)]
    crate::diagnostics::log_args(
        crate::diagnostics::Level::Debug,
        "launch",
        format_args!("Routing {presentation:?} for initial playback"),
    );
    let menu = app.menu_actions();
    match presentation {
        Presentation::Fullscreen => menu.invoke_request_fullscreen(true),
        Presentation::Music => {
            if !app.music_mode_state().get_music_mode() {
                menu.invoke_toggle_music_mode();
            }
        }
        Presentation::PictureInPicture => {
            if !app.get_picture_in_picture_active() {
                menu.invoke_toggle_picture_in_picture();
            }
        }
    }
}
