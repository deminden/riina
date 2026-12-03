//! Own the process-wide MediaPlayer endpoint and route it to one player window.
mod dispatch;

use super::{
    CommandSender, NativeVideoHost, PlaybackStore, PlayerWindow,
    ownership::{FocusOrder, PlaybackTarget},
    remote_profile::Profile,
};
use crate::{
    key_binding_preferences::Bindings,
    platform::{
        MediaEvent, SystemActivity, SystemMediaControls, active_poll::ActivePoll,
        player_input::some_player_window_is_focused, player_thumbnails::Samples,
    },
    player_ui::lifecycle::{AutomaticPause, PauseWhen},
};
use riina_core::{Phase, sync::lock};
use riina_ui::PlayerPreferences;
use slint::{ComponentHandle, Weak, winit_030::WinitWindowAccessor};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak as RcWeak},
    time::Duration,
};

const MEDIA_UPDATE_INTERVAL: Duration = Duration::from_millis(50);

thread_local! {
    static APPLICATION: RefCell<RcWeak<Application>> = const { RefCell::new(RcWeak::new()) };
}

pub(in crate::platform) fn wake_application() {
    if let Ok(Some(application)) = APPLICATION.try_with(|current| current.borrow().upgrade()) {
        application.wake();
    }
}

pub(crate) fn update_key_bindings(app: &PlayerWindow, name: &str, bindings: Rc<Bindings>) {
    let Ok(Some(application)) = APPLICATION.try_with(|current| current.borrow().upgrade()) else {
        return;
    };
    let route = application
        .routes
        .borrow()
        .iter()
        .find(|route| {
            // Slint's window is shared by all handles to this player instance.
            route
                .player
                .upgrade()
                .is_some_and(|player| std::ptr::eq(player.window(), app.window()))
        })
        .cloned();
    if let Some(route) = route {
        route
            .profile
            .replace(Some(Rc::new(Profile::new(name, bindings))));
        if route.sender.borrow().is_some() {
            application.wake();
        }
    }
}

struct Route {
    id: u64,
    player: Weak<PlayerWindow>,
    playback: PlaybackStore,
    sender: RefCell<Option<CommandSender>>,
    profile: RefCell<Option<Rc<Profile>>>,
    timeline: RefCell<Option<Samples>>,
    focused: Cell<bool>,
    automatic_pause: RefCell<AutomaticPause>,
}

impl Route {
    fn set_focus(&self, app: &PlayerWindow, focused: bool, another_player_focused: bool) {
        let was_focused = self.focused.replace(focused);
        if !app.global::<PlayerPreferences>().get_pause_when_inactive() {
            self.automatic_pause.borrow_mut().cancel();
        } else if focused || (was_focused && another_player_focused) {
            self.apply_inactive_pause(app, !focused);
        }
    }

    fn observe_activity(&self, app: &PlayerWindow, activity: SystemActivity) {
        let preferences = app.global::<PlayerPreferences>();
        match activity {
            SystemActivity::Inactive
                if self.focused.get() && preferences.get_pause_when_inactive() =>
            {
                self.apply_inactive_pause(app, true);
            }
            SystemActivity::Sleep => super::pause_for_suspend(app, &self.playback),
            _ => {}
        }
    }

    fn apply_inactive_pause(&self, app: &PlayerWindow, inactive: bool) {
        let sender = self.sender.borrow().clone();
        if let Some(sender) = sender {
            self.automatic_pause.borrow_mut().window_changed(
                app,
                &self.playback,
                &sender,
                inactive,
            );
        }
    }
}

struct Window {
    route: Rc<Route>,
    app: PlayerWindow,
    focused: bool,
}

struct Application {
    controls: RefCell<SystemMediaControls>,
    routes: RefCell<Vec<Rc<Route>>>,
    focus_order: RefCell<FocusOrder>,
    selected: Cell<Option<u64>>,
    active: Cell<bool>,
    next_id: Cell<u64>,
    poll: ActivePoll,
}

impl Application {
    fn shared() -> Rc<Self> {
        APPLICATION.with(|current| {
            if let Some(application) = current.borrow().upgrade() {
                return application;
            }
            let application = Rc::new(Self {
                controls: RefCell::new(SystemMediaControls::new(
                    crate::platform::playback_library(),
                )),
                routes: RefCell::default(),
                focus_order: RefCell::default(),
                selected: Cell::default(),
                active: Cell::new(true),
                next_id: Cell::new(1),
                poll: ActivePoll::default(),
            });
            *current.borrow_mut() = Rc::downgrade(&application);
            application
        })
    }

    fn wake(self: &Rc<Self>) {
        if self.routes.borrow().is_empty() {
            return;
        }
        let weak = Rc::downgrade(self);
        self.poll.start_if_idle(MEDIA_UPDATE_INTERVAL, move || {
            weak.upgrade()
                .is_some_and(|application| application.tick())
                .then_some(MEDIA_UPDATE_INTERVAL)
        });
    }

    fn tick(&self) -> bool {
        let windows = self
            .routes
            .borrow()
            .iter()
            .filter_map(|route| {
                let app = route.player.upgrade()?;
                route.sender.borrow().as_ref()?;
                let focused = app
                    .window()
                    .with_winit_window(|window| window.has_focus())
                    .unwrap_or(false);
                Some(Window {
                    route: route.clone(),
                    app,
                    focused,
                })
            })
            .collect::<Vec<_>>();
        let selected = self.focus_order.borrow_mut().select(
            windows
                .iter()
                .filter(|window| window.app.get_loaded())
                .map(|window| (window.route.id, window.focused)),
        );
        let owner = windows
            .iter()
            .find(|window| selected == Some(window.route.id));
        let published = self.publish(owner);
        let events = self.controls.borrow().drain_events().collect::<Vec<_>>();
        for event in events {
            match event {
                MediaEvent::Remote { target, action, .. }
                    if Some(target) == published && self.selected.get() == Some(target.window) =>
                {
                    if let Some(owner) = owner {
                        owner.dispatch(target, action);
                    }
                }
                MediaEvent::Remote { .. } => {}
                MediaEvent::Activity(activity) => {
                    match activity {
                        SystemActivity::Active => self.active.set(true),
                        SystemActivity::Inactive => self.active.set(false),
                        SystemActivity::Sleep => {}
                    }
                    for window in &windows {
                        if window.route.sender.borrow().is_some() {
                            window.route.observe_activity(&window.app, activity);
                        }
                    }
                }
            }
        }
        if self.active.get() {
            let any_focused = some_player_window_is_focused();
            for window in windows {
                if window.route.sender.borrow().is_some() {
                    window
                        .route
                        .set_focus(&window.app, window.focused, any_focused);
                }
            }
        }
        published.is_some()
    }

    fn publish(&self, owner: Option<&Window>) -> Option<PlaybackTarget> {
        let mut controls = self.controls.borrow_mut();
        let selected = owner.map(|window| window.route.id);
        if self.selected.replace(selected) != selected {
            let timeline = owner.and_then(|window| window.route.timeline.borrow().clone());
            controls.switch_player(timeline.as_ref().map(|samples| &samples.controller));
        }
        let configured = owner.and_then(|owner| {
            let enabled = owner
                .app
                .global::<PlayerPreferences>()
                .get_key_binding_use_system_media_controls();
            if !enabled {
                return None;
            }
            let profile = owner.route.profile.borrow().clone()?;
            Some((owner, profile))
        });
        let Some((owner, profile)) = configured else {
            controls.set_remote_target(None);
            controls.synchronize(None);
            return None;
        };
        let preferences = owner.app.global::<PlayerPreferences>();
        controls.synchronize(Some(profile));
        let playback = lock(&owner.route.playback).clone();
        let target = (!matches!(
            playback.phase,
            Phase::Stopped | Phase::Loading | Phase::Failed
        ))
        .then_some(PlaybackTarget {
            window: owner.route.id,
            generation: playback.generation,
        });
        controls.publish_playback(&playback, preferences.get_thumbnail_preview_enabled());
        controls.set_remote_target(target);
        target
    }

    fn remove(self: &Rc<Self>, route: u64) {
        self.routes
            .borrow_mut()
            .retain(|registered| registered.id != route);
        self.focus_order.borrow_mut().remove(route);
        if self.selected.get() == Some(route) {
            self.publish(None);
            if !self.routes.borrow().is_empty() {
                self.wake();
            }
        }
        if self.routes.borrow().is_empty() {
            self.poll.stop();
        }
    }
}

impl Window {
    fn dispatch(&self, target: PlaybackTarget, action: crate::platform::RemoteMediaAction) {
        let sender = self.route.sender.borrow().clone();
        let (generation, seekable) = {
            let playback = lock(&self.route.playback);
            (playback.generation, playback.seekable)
        };
        if target.generation == generation
            && self
                .app
                .global::<PlayerPreferences>()
                .get_key_binding_use_system_media_controls()
            && let Some(sender) = sender
        {
            dispatch::apply(&self.app, action, &sender, generation, seekable);
        }
    }
}

pub(crate) struct SystemMediaSession {
    application: Rc<Application>,
    route: Rc<Route>,
}

impl SystemMediaSession {
    pub(crate) fn new(
        app: &PlayerWindow,
        playback: PlaybackStore,
        _: Option<Weak<NativeVideoHost>>,
    ) -> Self {
        let application = Application::shared();
        let id = application.next_id.get();
        application.next_id.set(id + 1);
        let route = Rc::new(Route {
            id,
            player: app.as_weak(),
            playback,
            sender: RefCell::default(),
            profile: RefCell::default(),
            timeline: RefCell::default(),
            focused: Cell::default(),
            automatic_pause: RefCell::new(AutomaticPause::new(PauseWhen::Inactive)),
        });
        application.routes.borrow_mut().push(route.clone());
        app.on_system_media_observation_changed(wake_application);
        Self { application, route }
    }

    pub(crate) fn bind(&self, sender: &CommandSender) {
        self.route.sender.replace(Some(sender.clone()));
        self.application.wake();
    }

    pub(super) fn store_timeline_samples(&self, samples: &Samples) {
        self.route.timeline.replace(Some(samples.clone()));
    }

    pub(crate) fn prepare_to_close(&self) {
        self.route.sender.take();
        self.route.timeline.take();
        self.application.remove(self.route.id);
    }
}

impl Drop for SystemMediaSession {
    fn drop(&mut self) {
        self.prepare_to_close();
    }
}
