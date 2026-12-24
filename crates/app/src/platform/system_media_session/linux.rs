//! Share one MPRIS endpoint across Linux player windows.
mod actions;
mod artwork;
mod broker;
mod interface;
mod projection;
mod suspend;
mod track_list;

use super::{
    CommandSender, DESKTOP_REFRESH_INTERVAL, NativeVideoHost, PlaybackStore, PlayerWindow,
    pause_for_suspend,
};
use crate::platform::{active_poll::ActivePoll, player_thumbnails::Samples};
use crate::{background::CancellableTask, platform::inactive_playback};
use artwork::Artwork;
use interface::{Operation, Request};
use projection::Snapshot;
use riina_core::sync::lock;
use slint::{ComponentHandle, Weak, winit_030::WinitWindowAccessor};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak as RcWeak},
    sync::atomic::{AtomicU64, Ordering},
};
use tokio::sync::watch;

thread_local! {
    static APPLICATION: RefCell<RcWeak<Application>> = const { RefCell::new(RcWeak::new()) };
}

/// Run a D-Bus watcher until it ends or the task is dropped, and hand a
/// failure to `report`.
fn watch_bus(
    name: &str,
    watcher: impl Future<Output = zbus::Result<()>> + Send + 'static,
    report: impl FnOnce(zbus::Error) + Send + 'static,
) -> std::io::Result<CancellableTask> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    CancellableTask::spawn(name, move |stop| {
        let result = runtime.block_on(async {
            tokio::select! {
                biased;
                _ = stop => Ok(()),
                result = watcher => result,
            }
        });
        if let Err(error) = result {
            report(error);
        }
    })
}

struct Route {
    id: u64,
    app: Weak<PlayerWindow>,
    playback: PlaybackStore,
    sender: Option<CommandSender>,
    artwork: RefCell<Artwork>,
    timeline: Option<Samples>,
}

impl Route {
    fn target(&self) -> Option<PlayerWindow> {
        self.sender.as_ref()?;
        let app = self.app.upgrade()?;
        app.player_preferences()
            .get_key_binding_use_system_media_controls()
            .then_some(app)
    }
}

struct Application {
    id: u64,
    routes: RefCell<Vec<Route>>,
    last_focused: Cell<Option<u64>>,
    snapshots: watch::Sender<Snapshot>,
    receiver: RefCell<Option<watch::Receiver<Snapshot>>>,
    broker: RefCell<Option<CancellableTask>>,
    suspend: RefCell<Option<CancellableTask>>,
    poll: ActivePoll,
}

impl Application {
    fn shared() -> Rc<Self> {
        APPLICATION.with(|existing| {
            if let Some(app) = existing.borrow().upgrade() {
                return app;
            }
            let id = next_id();
            let (snapshots, receiver) = watch::channel(Snapshot::default());
            let app = Rc::new(Self {
                id,
                routes: RefCell::default(),
                last_focused: Cell::new(None),
                snapshots,
                receiver: RefCell::new(Some(receiver)),
                broker: RefCell::default(),
                suspend: RefCell::default(),
                poll: ActivePoll::default(),
            });
            *existing.borrow_mut() = Rc::downgrade(&app);
            app
        })
    }

    fn wake(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.poll.start_if_idle(DESKTOP_REFRESH_INTERVAL, move || {
            weak.upgrade()
                .is_some_and(|app| app.refresh())
                .then_some(DESKTOP_REFRESH_INTERVAL)
        });
    }

    fn refresh(&self) -> bool {
        let routes = self.routes.borrow();
        let previous_route = self.snapshots.borrow().active_route();
        let selected = routes
            .iter()
            .filter_map(|route| {
                let app = route.target();
                let playback = lock(&route.playback).clone();
                let artwork_generation = app
                    .as_ref()
                    .filter(|app| {
                        app.get_loaded()
                            && playback.phase.has_loaded_file()
                            && !playback.engine_shutdown
                    })
                    .map(|_| playback.generation);
                route
                    .artwork
                    .borrow_mut()
                    .retain_generation(artwork_generation);
                let app = app?;
                if !app.get_loaded()
                    && !(previous_route == Some(route.id)
                        && playback.phase == riina_core::Phase::Loading)
                {
                    return None;
                }
                let focused = app
                    .window()
                    .with_winit_window(|window| window.has_focus())
                    .unwrap_or(false);
                let priority = if focused {
                    2
                } else {
                    u8::from(self.last_focused.get() == Some(route.id))
                };
                Some((priority, route, app, playback))
            })
            .max_by_key(|(priority, _, _, _)| *priority);
        let snapshot =
            selected.map_or_else(Snapshot::default, |(priority, route, app, playback)| {
                // Remember observed focus. With no keyboard seat, the newest ready
                // window remains the fallback when desktop controls open media.
                if priority == 2 {
                    self.last_focused.set(Some(route.id));
                }
                let mut snapshot = Snapshot::read(route.id, &playback, app.get_fullscreen());
                if let Some(media) = snapshot.media.as_mut() {
                    let thumbnail_preview_enabled =
                        app.player_preferences().get_thumbnail_preview_enabled();
                    media.artwork_uri = route.artwork.borrow_mut().synchronize(
                        &playback,
                        route.timeline.as_ref(),
                        thumbnail_preview_enabled,
                    );
                }
                snapshot
            });
        if snapshot.media.is_some() {
            self.start_broker();
        }
        let active = snapshot.active_route().is_some();
        self.snapshots.send_if_modified(|current| {
            if *current == snapshot {
                return false;
            }
            *current = snapshot;
            true
        });
        active
    }

    fn start_broker(&self) {
        let Some(receiver) = self.receiver.borrow_mut().take() else {
            return;
        };
        let id = self.id;
        match broker::start(id, receiver, move |request| {
            // Fails only after the event loop has closed, when the update has no recipient.
            let _ = slint::invoke_from_event_loop(move || {
                APPLICATION.with(|current| {
                    let owner = current.borrow().upgrade().filter(|owner| owner.id == id);
                    if let Some(owner) = owner {
                        owner.deliver(request);
                    }
                });
            });
        }) {
            Ok(worker) => *self.broker.borrow_mut() = Some(worker),
            Err(error) => {
                crate::diagnostics::warn!("Could not start Linux system media controls: {error}");
            }
        }
    }

    fn start_suspend_observer(&self) {
        let mut observer = self.suspend.borrow_mut();
        if observer
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
        {
            return;
        }
        let id = self.id;
        match suspend::start(move || {
            // Fails only after the event loop has closed, when the update has no recipient.
            let _ = slint::invoke_from_event_loop(move || {
                let application = APPLICATION.with(|current| current.borrow().upgrade());
                if let Some(application) = application.filter(|owner| owner.id == id) {
                    application.pause_for_suspend();
                }
            });
        }) {
            Ok(worker) => *observer = Some(worker),
            Err(error) => {
                crate::diagnostics::warn!("Could not start the Linux sleep observer: {error}")
            }
        }
    }

    fn pause_for_suspend(&self) {
        for route in self.routes.borrow().iter() {
            if route.sender.is_some()
                && let Some(app) = route.app.upgrade()
            {
                pause_for_suspend(&app, &route.playback);
            }
        }
    }

    fn deliver(&self, request: Request) {
        match request {
            Request::Quit => {
                // Each registered player delegates Quit to the same player manager.
                let target = self.routes.borrow().iter().find_map(Route::target);
                if let Some(app) = target {
                    app.menu_actions().invoke_quit_riina();
                }
            }
            Request::Window { route, action } => {
                if self.snapshots.borrow().active_route() != Some(route) {
                    return;
                }
                let target = self
                    .routes
                    .borrow()
                    .iter()
                    .find(|candidate| candidate.id == route)
                    .and_then(Route::target);
                if let Some(app) = target {
                    actions::apply_window(&app, action);
                }
            }
            Request::Playback {
                route,
                generation,
                operation,
            } => self.deliver_playback(route, generation, operation),
        }
    }

    fn deliver_playback(&self, route_id: u64, generation: u64, operation: Operation) {
        let accepted = self
            .snapshots
            .borrow()
            .media
            .as_ref()
            .is_some_and(|media| media.route == route_id && media.generation == generation);
        if !accepted {
            return;
        }
        let recipient = self.routes.borrow().iter().find_map(|route| {
            if route.id != route_id || lock(&route.playback).generation != generation {
                return None;
            }
            Some((
                route.target()?,
                route.playback.clone(),
                route.sender.clone()?,
            ))
        });
        if let Some((app, latest, sender)) = recipient {
            actions::apply(&app, &latest, &sender, generation, operation);
        }
    }
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub(crate) struct SystemMediaSession {
    application: Rc<Application>,
    route: u64,
    focus: RefCell<Option<inactive_playback::Registration>>,
}

impl SystemMediaSession {
    pub(crate) fn new(
        app: &PlayerWindow,
        playback: PlaybackStore,
        owner: Option<Weak<NativeVideoHost>>,
    ) -> Self {
        let focus = inactive_playback::Registration::new(app, owner, playback.clone());
        let application = Application::shared();
        let route = next_id();
        application.routes.borrow_mut().push(Route {
            id: route,
            app: app.as_weak(),
            playback,
            sender: None,
            artwork: RefCell::default(),
            timeline: None,
        });
        let weak = Rc::downgrade(&application);
        app.on_system_media_observation_changed(move || {
            if let Some(application) = weak.upgrade() {
                application.wake();
            }
        });
        Self {
            application,
            route,
            focus: RefCell::new(Some(focus)),
        }
    }

    pub(crate) fn bind(&self, sender: &CommandSender) {
        if let Some(focus) = self.focus.borrow().as_ref() {
            focus.bind(sender);
        }
        if let Some(route) = self
            .application
            .routes
            .borrow_mut()
            .iter_mut()
            .find(|route| route.id == self.route)
        {
            route.sender = Some(sender.clone());
        }
        self.application.start_suspend_observer();
        if self.application.refresh() {
            self.application.wake();
        }
    }

    pub(crate) fn prepare_to_close(&self) {
        self.focus.borrow_mut().take();
        self.application
            .routes
            .borrow_mut()
            .retain(|route| route.id != self.route);
        if !self.application.refresh() {
            self.application.poll.stop();
        }
    }

    pub(super) fn store_timeline_samples(&self, samples: &Samples) {
        if let Some(route) = self
            .application
            .routes
            .borrow_mut()
            .iter_mut()
            .find(|route| route.id == self.route)
        {
            route.timeline = Some(samples.clone());
        }
    }
}

impl Drop for SystemMediaSession {
    fn drop(&mut self) {
        self.prepare_to_close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use i_slint_backend_testing::mock_elapsed_time;
    use riina_core::{Phase, Playback};
    use std::sync::Arc;

    #[test]
    fn mpris_polling_stops_at_idle_and_restarts_from_player_observations() {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        let playback = PlaybackStore::default();
        let session = SystemMediaSession::new(&app, playback.clone(), None);
        let application = &session.application;
        // Observe the broker's published state without connecting to a desktop bus.
        application.receiver.take();
        let (sender, _engine) = CommandSender::recording(4);
        application.routes.borrow_mut()[0].sender = Some(sender);
        let prefs = app.player_preferences();
        prefs.set_key_binding_use_system_media_controls(true);
        let tick = || {
            slint::platform::update_timers_and_animations();
            mock_elapsed_time(DESKTOP_REFRESH_INTERVAL);
        };
        tick();
        assert!(!application.poll.is_running());

        *lock(&playback) = Arc::new(Playback {
            phase: Phase::Paused,
            paused: true,
            generation: 1,
            ..Playback::default()
        });
        app.set_loaded(true);
        tick();
        assert!(application.poll.is_running());
        assert_eq!(
            application.snapshots.borrow().active_route(),
            Some(session.route)
        );

        prefs.set_key_binding_use_system_media_controls(false);
        tick();
        assert!(!application.poll.is_running());
        assert_eq!(application.snapshots.borrow().active_route(), None);

        prefs.set_key_binding_use_system_media_controls(true);
        tick();
        assert_eq!(
            application.snapshots.borrow().active_route(),
            Some(session.route)
        );

        app.set_loaded(false);
        *lock(&playback) = Arc::new(Playback::default());
        tick();
        assert!(!application.poll.is_running());
        assert_eq!(application.snapshots.borrow().active_route(), None);
    }
}
