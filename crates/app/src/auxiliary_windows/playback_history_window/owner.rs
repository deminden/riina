//! Own the History window and resolve live playback destinations at activation.
use super::{
    CollapsedGroups, HistoryState, availability::Availability, layout::Layout, open_request,
    report, revision,
};
use crate::auxiliary_windows::WindowError;
use crate::repeating_timer::RepeatingTimer;
use crate::{
    PlaybackHistoryWindow, PlaybackStore, PlayerWindow, player::surface::PlayerDisplay,
    player_ui::InitialMedia,
};
use riina_core::{Phase, Playback, playback_history::Entry, sync::lock};
use slint::{
    CloseRequestResponse, ComponentHandle,
    winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent},
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    path::PathBuf,
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

pub(crate) type HistorySync = Arc<dyn Fn(&[Entry]) -> Result<(), PluginSyncError> + Send + Sync>;

/// Why the playback history could not be shared with plugins.
#[derive(Debug)]
pub(crate) enum PluginSyncError {
    /// The latest playback state is held by a thread that panicked.
    PlaybackUnavailable,
    /// The plugin host refused the updated file context.
    Host(crate::plugin_host::PluginHostError),
}

impl std::fmt::Display for PluginSyncError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PlaybackUnavailable => formatter.write_str("latest playback lock poisoned"),
            Self::Host(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for PluginSyncError {}

/// Temporary bridge for history callers that still report text.
impl From<PluginSyncError> for String {
    fn from(error: PluginSyncError) -> Self {
        error.to_string()
    }
}
type Launch = Box<dyn Fn(&PlaybackHistoryWindow, InitialMedia) -> Result<(), String>>;

#[derive(Clone)]
pub(crate) struct Archive {
    pub(crate) history: HistoryState,
    pub(crate) preferences_path: PathBuf,
}

#[cfg(any(test, target_os = "macos"))]
impl Archive {
    fn load(preferences_path: PathBuf) -> Result<Self, WindowError> {
        let path = crate::playback_history_store::path_for_preferences(&preferences_path);
        let entries = crate::playback_history_store::load(&path)?;
        let history = crate::playback_history::shared_playback_history_state(
            path.clone(),
            entries,
            Some(path),
            Some(preferences_path.with_file_name("watch-later")),
        );
        Ok(Self {
            history,
            preferences_path,
        })
    }
}

#[derive(Default)]
pub(crate) struct ApplicationHistory {
    window: RefCell<Option<PlaybackHistoryWindow>>,
    layout: RefCell<Option<Layout>>,
    timer: Rc<RepeatingTimer>,
    groups: CollapsedGroups,
    availability: Availability,
    destinations: RefCell<Vec<PlayerRoute>>,
    next_id: Cell<u64>,
    open_generation: Arc<AtomicU64>,
    launch: OnceCell<Launch>,
    close: OnceCell<Box<dyn Fn()>>,
}

#[derive(Clone)]
struct PlayerRoute {
    id: u64,
    window: slint::Weak<PlayerWindow>,
    player: riina_mpv::CommandSender,
    playback: PlaybackStore,
    sync: HistorySync,
    display: PlayerDisplay,
}

pub(crate) fn player_is_non_idle(playback: &Playback) -> bool {
    // A core can enter the stopped phase before mpv confirms it is idle.
    !playback.engine_shutdown
        && !playback.idle_active
        && (playback.generation != 0 || playback.phase != Phase::Stopped)
}

impl PlayerRoute {
    fn visible_window(&self) -> Option<PlayerWindow> {
        let app = self.window.upgrade()?;
        self.display.switchable(&app)?;
        Some(app)
    }
}

pub(crate) struct Registration {
    owner: Weak<ApplicationHistory>,
    id: u64,
}

impl Drop for Registration {
    fn drop(&mut self) {
        if let Some(owner) = self.owner.upgrade() {
            owner
                .destinations
                .borrow_mut()
                .retain(|route| route.id != self.id);
            owner.refresh_player_activity();
        }
    }
}

impl ApplicationHistory {
    #[cfg(target_os = "macos")]
    pub(crate) fn clear_from_settings(&self, path: &std::path::Path) -> Result<usize, WindowError> {
        let archive = Archive::load(path.to_owned())?;
        let mut history = archive
            .history
            .lock()
            .map_err(|_| "Playback History is unavailable")?;
        history.clear(path).map_err(WindowError::from)
    }

    pub(crate) fn bind(
        &self,
        launch: impl Fn(&PlaybackHistoryWindow, InitialMedia) -> Result<(), String> + 'static,
        close: impl Fn() + 'static,
    ) {
        // The value is set once; a later attempt keeps the first value.
        let _ = self.launch.set(Box::new(launch));
        // The value is set once; a later attempt keeps the first value.
        let _ = self.close.set(Box::new(close));
    }

    pub(crate) fn install(
        self: &Rc<Self>,
        app: &PlayerWindow,
        player: riina_mpv::CommandSender,
        archive: Archive,
        sync: HistorySync,
        display: PlayerDisplay,
        playback: PlaybackStore,
    ) -> Registration {
        let id = self.next_id.get().wrapping_add(1);
        self.next_id.set(id);
        self.destinations.borrow_mut().insert(
            0,
            PlayerRoute {
                id,
                window: app.as_weak(),
                player,
                playback,
                sync,
                display,
            },
        );
        self.refresh_player_activity();
        let weak = Rc::downgrade(self);
        app.on_history_player_activated(move || {
            if let Some(owner) = weak.upgrade() {
                owner.activate(id);
            }
        });
        let weak = Rc::downgrade(self);
        let app_handle = app.as_weak();
        app.menu_actions().on_show_playback_history(move || {
            let (Some(owner), Some(app)) = (weak.upgrade(), app_handle.upgrade()) else {
                return;
            };
            owner.activate(id);
            if let Err(error) = owner.show(Some(&app), &archive) {
                crate::diagnostics::report(
                    &app,
                    format!("Could not open Playback History: {error}"),
                );
            }
        });
        Registration {
            owner: Rc::downgrade(self),
            id,
        }
    }

    fn activate(&self, id: u64) {
        let mut destinations = self.destinations.borrow_mut();
        if let Some(index) = destinations.iter().position(|route| route.id == id) {
            destinations[index..].rotate_left(1);
        }
    }

    fn active_player(&self) -> Option<(PlayerWindow, PlayerRoute)> {
        self.destinations.borrow().iter().rev().find_map(|route| {
            let app = route.window.upgrade()?;
            (!crate::player::surface::is_parked(&app)).then(|| (app, route.clone()))
        })
    }

    pub(crate) fn browser_destination(&self) -> Option<(PlayerWindow, PlayerDisplay)> {
        self.active_player()
            .map(|(app, route)| (app, route.display))
    }

    fn history_destination(&self) -> Option<(PlayerWindow, PlayerRoute)> {
        self.destinations
            .borrow()
            .iter()
            .rev()
            .find_map(|route| Some((route.visible_window()?, route.clone())))
    }

    pub(crate) fn refresh_player_activity(&self) {
        let window = self.window.borrow();
        if let Some(window) = window.as_ref() {
            let any_active = self.destinations.borrow().iter().any(|route| {
                route.window.upgrade().is_some() && player_is_non_idle(&lock(&route.playback))
            });
            window.set_show_play_in_new_window(any_active);
        }
    }

    pub(crate) fn sync_plugins(&self, entries: &[Entry]) -> Result<(), PluginSyncError> {
        let routes = self.destinations.borrow().clone();
        let mut failure = None;
        for route in routes {
            if let Err(error) = (route.sync)(entries) {
                failure.get_or_insert(error);
            }
        }
        failure.map_or(Ok(()), Err)
    }

    pub(super) fn request_open(
        self: &Rc<Self>,
        window: &PlaybackHistoryWindow,
        paths: Vec<String>,
        intent: open_request::Intent,
    ) {
        if paths.is_empty() {
            return;
        }
        let generation = self
            .open_generation
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        let current = self.open_generation.clone();
        let (ready, result) = tokio::sync::oneshot::channel();
        if let Err(error) = crate::background::spawn_named("riina-history-open", move || {
            let prepared =
                open_request::prepare(paths, || current.load(Ordering::Relaxed) != generation);
            // The requester may have stopped waiting; the reply then has no recipient.
            let _ = ready.send(prepared);
        }) {
            report(
                window,
                format!("Could not prepare Playback History files: {error}"),
            );
            return;
        }

        window.set_status_text("Opening…".into());
        let owner = Rc::downgrade(self);
        let target = window.as_weak();
        if let Err(error) = slint::spawn_local(async move {
            let result = result.await;
            let (Some(owner), Some(window)) = (owner.upgrade(), target.upgrade()) else {
                return;
            };
            if owner.open_generation.load(Ordering::Relaxed) != generation
                || !window.window().is_visible()
            {
                return;
            }
            if let Ok(Some(prepared)) = result {
                if prepared.missing_local_source {
                    owner.availability.recheck();
                }
                if prepared.paths.is_empty() {
                    window.set_status_text("No playable history items are available".into());
                    return;
                }
                window.set_status_text(Default::default());
                if let Err(error) = owner.dispatch_open(&window, prepared.paths, intent) {
                    report(
                        &window,
                        format!("Could not open media from Playback History: {error}"),
                    );
                }
            } else {
                window.set_status_text("Could not prepare Playback History files".into());
            }
        }) {
            self.cancel_pending_open();
            report(
                window,
                format!("Could not open Playback History files: {error}"),
            );
        }
    }

    fn cancel_pending_open(&self) {
        self.open_generation.fetch_add(1, Ordering::Relaxed);
    }

    fn dispatch_open(
        &self,
        window: &PlaybackHistoryWindow,
        paths: Vec<String>,
        intent: open_request::Intent,
    ) -> Result<(), WindowError> {
        use open_request::Intent;

        if let Some((app, route)) = self.history_destination()
            && intent.reuse_current_player()?
        {
            return match intent {
                Intent::DoubleClick { .. } => {
                    crate::media_open::history_entry(&app, &route.display, &paths[0], route.player)
                        .map_err(WindowError::from)
                }
                _ => crate::media_open::history_playlist(&app, &route.display, paths, route.player)
                    .map_err(WindowError::from),
            };
        }

        let launch = self.launch.get().ok_or("Riina is closing")?;
        // A History open asks the manager for a player directly. File Open's
        // duplicate-document filter does not apply to this action.
        let media = InitialMedia {
            files: paths.into_iter().map(Into::into).collect(),
            explicit_playlist: !matches!(intent, Intent::DoubleClick { .. }),
            ..InitialMedia::default()
        };
        launch(window, media).map_err(WindowError::from)
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn show_from_application(
        self: &Rc<Self>,
        preferences_path: PathBuf,
    ) -> Result<(), WindowError> {
        let archive = Archive::load(preferences_path)?;
        self.show(None, &archive).map_err(WindowError::message)
    }

    fn show(
        self: &Rc<Self>,
        app: Option<&PlayerWindow>,
        archive: &Archive,
    ) -> Result<(), slint::PlatformError> {
        let (window, creating) = crate::auxiliary_windows::reuse_or_create(
            &self.window,
            || -> Result<_, slint::PlatformError> {
                let window = PlaybackHistoryWindow::new()?;
                crate::appearance_preferences::install_system_typography(&window);
                crate::auxiliary_windows::appearance::follow_player(&window);
                riina_ui::bind_caption_text(&window);
                let layout = Layout::load(&archive.preferences_path);
                layout.restore_columns(&window);
                *self.layout.borrow_mut() = Some(layout);
                super::connect_window(
                    &window,
                    super::WindowConnection {
                        archive: archive.clone(),
                        collapsed_groups: self.groups.clone(),
                        owner: Rc::downgrade(self),
                        confirmation: Rc::default(),
                        availability: self.availability.clone(),
                    },
                );
                self.connect_close(&window);
                let availability = self.availability.clone();
                let history = window.as_weak();
                window.window().on_winit_window_event(move |_, event| {
                    if matches!(event, WindowEvent::Focused(true))
                        && history
                            .upgrade()
                            .is_some_and(|window| window.window().is_visible())
                    {
                        availability.recheck();
                    }
                    EventResult::Propagate
                });
                *self.window.borrow_mut() = Some(window.clone_strong());
                Ok(window)
            },
        )?;
        self.refresh_player_activity();
        self.availability.clear();
        let mut last_revision = (revision(&archive.history), self.availability.revision());
        crate::platform::show_window(&window)?;
        if creating && let Some(layout) = self.layout.borrow().as_ref() {
            layout.place(&window, app);
        }
        crate::playback_history::progress::refresh_on_open(&archive.history);
        super::refresh(&window, &archive.history, &self.groups, &self.availability);
        crate::platform::apply_window_material(&window, crate::platform::SurfaceRole::History);
        window.window().with_winit_window(|window| {
            window.set_minimized(false);
            window.focus_window();
        });
        let history = archive.history.clone();
        let groups = self.groups.clone();
        let availability = self.availability.clone();
        let owner = Rc::downgrade(self);
        super::super::visible_refresh::run(
            &window,
            &self.timer,
            Duration::from_millis(500),
            move |window| {
                crate::playback_history::progress::refresh_if_changed(&history);
                if let Some(owner) = owner.upgrade()
                    && let Some(layout) = owner.layout.borrow_mut().as_mut()
                {
                    layout.sample(window.window());
                }
                let current_revision = (revision(&history), availability.revision());
                if last_revision != current_revision {
                    super::refresh(window, &history, &groups, &availability);
                    last_revision = current_revision;
                }
            },
        );
        Ok(())
    }

    fn connect_close(self: &Rc<Self>, window: &PlaybackHistoryWindow) {
        let weak = Rc::downgrade(self);
        let history = window.as_weak();
        window.window().on_close_requested(move || {
            if let Some(owner) = weak.upgrade() {
                owner.cancel_pending_open();
            }
            if let Some(history) = history.upgrade() {
                history.invoke_dismiss_search_menu();
                history.invoke_answer_confirmation(false);
            }
            let weak = weak.clone();
            // The application can create or release windows during this action.
            if slint::spawn_local(async move {
                if let Some(owner) = weak.upgrade() {
                    owner.hide();
                    crate::auxiliary_windows::release_closed(
                        &owner,
                        |owner| &owner.window,
                        ComponentHandle::window,
                    );
                    if let Some(closed) = owner.close.get() {
                        closed();
                    }
                }
            })
            .is_ok()
            {
                CloseRequestResponse::KeepWindowShown
            } else {
                CloseRequestResponse::HideWindow
            }
        });
    }

    pub(crate) fn is_visible(&self) -> bool {
        self.window
            .borrow()
            .as_ref()
            .is_some_and(|window| window.window().is_visible())
    }

    pub(crate) fn hide(&self) {
        self.cancel_pending_open();
        self.timer.stop();
        self.availability.clear();
        if let Some(window) = self.window.borrow().as_ref() {
            if window.window().is_visible()
                && let Some(layout) = self.layout.borrow_mut().as_mut()
                && let Err(error) = layout.save(window)
            {
                crate::diagnostics::warn!("Could not save the Playback History layout: {error}");
            }
            window.set_status_text(Default::default());
            window.invoke_dismiss_search_menu();
            window.invoke_answer_confirmation(false);
            // A window that is already closing has nothing left to hide.
            let _ = window.hide();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn windowless_history_uses_the_players_shared_persistent_archive()
    -> Result<(), Box<dyn std::error::Error>> {
        let profile = riina_test_support::TempDir::new("windowless-history-archive")?;
        let preferences = profile.path().join("preferences.json");
        let history_path = crate::playback_history_store::path_for_preferences(&preferences);
        let entry = Entry {
            path: "saved-film.mkv".into(),
            title: Some("Saved Film".into()),
            watch_later_key: None,
            date_ms: 42,
            progress: None,
            duration: 8.0,
        };
        crate::playback_history_store::save(&history_path, std::slice::from_ref(&entry))?;

        let archive = Archive::load(preferences.clone())?;
        let player_state = crate::playback_history::shared_playback_history_state(
            history_path.clone(),
            Vec::new(),
            Some(history_path.clone()),
            Some(preferences.with_file_name("watch-later")),
        );
        assert!(Arc::ptr_eq(&archive.history, &player_state));
        let mut history = riina_core::sync::lock(&player_state);
        assert_eq!(history.entries(), std::slice::from_ref(&entry));
        assert_eq!(history.remove_paths([entry.path.as_str()])?, 1);
        assert!(crate::playback_history_store::load(&history_path)?.is_empty());
        Ok(())
    }
    #[test]
    fn history_retains_one_window_and_releases_closed_player_routes()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let profile = riina_test_support::TempDir::new("history-window-routes")?;
        let owner = Rc::new(ApplicationHistory::default());
        let launches = Rc::new(RefCell::new(Vec::new()));
        let launched = launches.clone();
        owner.bind(
            move |_, media| {
                launched.borrow_mut().push(media);
                Ok(())
            },
            || {},
        );
        let archive = Archive {
            history: Arc::default(),
            preferences_path: profile.path().join("preferences.json"),
        };
        owner.show(None, &archive)?;
        let history = owner.window.borrow().as_ref().unwrap().clone_strong();
        assert!(history.window().is_visible());
        assert!(owner.active_player().is_none());
        assert!(!history.get_show_play_in_new_window());
        history.set_search_text("saved search".into());
        let updates = Arc::new(AtomicUsize::default());
        let register = |name: &str| -> Result<_, slint::PlatformError> {
            let window = PlayerWindow::new()?;
            window.set_document_title(name.into());
            let (sender, _test_engine) = riina_mpv::CommandSender::recording(1);
            let updates = updates.clone();
            let playback = PlaybackStore::default();
            let route = owner.install(
                &window,
                sender,
                archive.clone(),
                Arc::new(move |_| {
                    updates.fetch_add(1, Ordering::Relaxed);
                    Ok(())
                }),
                PlayerDisplay::default(),
                playback.clone(),
            );
            Ok((window, route, playback))
        };
        let (first, first_route, first_playback) = register("First player")?;
        let (second, second_route, second_playback) = register("Second player")?;
        first.show()?;
        first.set_loaded(true);
        first.menu_actions().invoke_show_playback_history();
        second.menu_actions().invoke_show_playback_history();
        assert_eq!(
            owner.window.borrow().as_ref().unwrap().get_search_text(),
            "saved search"
        );
        let active_title = || owner.active_player().unwrap().0.get_window_title();
        assert_eq!(active_title(), "Second player");
        assert_eq!(
            owner.history_destination().unwrap().0.get_window_title(),
            "First player"
        );
        first.invoke_history_player_activated();
        assert_eq!(active_title(), "First player");

        assert!(!history.get_show_play_in_new_window());
        *lock(&first_playback) = Arc::new(Playback {
            phase: Phase::Loading,
            generation: 1,
            ..Playback::default()
        });
        owner.refresh_player_activity();
        assert!(history.get_show_play_in_new_window());
        *lock(&first_playback) = Arc::new(Playback {
            phase: Phase::Ended,
            generation: 1,
            idle_active: true,
            ..Playback::default()
        });
        owner.refresh_player_activity();
        assert!(!history.get_show_play_in_new_window());
        *lock(&second_playback) = Arc::new(Playback {
            phase: Phase::Paused,
            generation: 1,
            ..Playback::default()
        });
        owner.refresh_player_activity();
        assert!(history.get_show_play_in_new_window());

        let double_click = || open_request::Intent::DoubleClick {
            preferences_path: archive.preferences_path.clone(),
        };
        let files = || vec!["one.mkv".into()];
        let generation = first.get_media_request_generation();
        owner.dispatch_open(&history, files(), double_click())?;
        owner.dispatch_open(&history, files(), open_request::Intent::PlayInNewWindow)?;
        assert_eq!(first.get_media_request_generation(), generation);
        let requests = launches.take();
        assert!(!requests[0].explicit_playlist);
        assert!(requests[1].explicit_playlist);
        assert_eq!(requests[0].files, ["one.mkv"]);
        assert_eq!(requests[1].files, ["one.mkv"]);

        owner.dispatch_open(&history, files(), open_request::Intent::Play)?;
        assert_eq!(first.get_media_request_generation(), generation + 1);
        let preferences = riina_core::Preferences {
            allow_multiple_windows: false,
            ..riina_core::Preferences::default()
        };
        crate::preference_store::Writer::new(archive.preferences_path.clone(), preferences.clone())
            .save(&preferences)?;
        owner.dispatch_open(&history, files(), double_click())?;
        assert_eq!(first.get_media_request_generation(), generation + 2);
        assert!(launches.borrow().is_empty());

        assert!(owner.sync_plugins(&[]).is_ok());
        assert_eq!(updates.load(Ordering::Relaxed), 2);
        drop(first_route);
        assert_eq!(active_title(), "Second player");
        assert!(owner.history_destination().is_none());
        assert!(history.get_show_play_in_new_window());
        drop(second_route);
        assert!(owner.is_visible());
        assert!(owner.active_player().is_none());
        assert!(!history.get_show_play_in_new_window());
        owner.dispatch_open(
            &history,
            vec!["one.mkv".into(), "two.mkv".into()],
            open_request::Intent::PlayInNewWindow,
        )?;
        assert!(launches.borrow()[0].explicit_playlist);
        assert_eq!(launches.borrow()[0].files, ["one.mkv", "two.mkv"]);
        owner.dispatch_open(&history, files(), open_request::Intent::Play)?;
        assert!(launches.borrow()[1].explicit_playlist);
        owner.dispatch_open(&history, vec!["three.mkv".into()], double_click())?;
        assert!(launches.borrow()[2].resume_position.is_none());
        assert!(!launches.borrow()[2].explicit_playlist);
        first.hide()?;
        owner.hide();
        assert!(!owner.is_visible());
        Ok(())
    }
}
