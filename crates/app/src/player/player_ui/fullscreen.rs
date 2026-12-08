//! Confirm window mode changes before applying playback or compact-window effects.
mod engine;

use crate::automatic_music_mode;
use crate::platform::fullscreen_window::{self, Completion, FullscreenWindow, GeometryRepair};
use crate::repeating_timer::RepeatingTimer;
use crate::{NativeVideoHost, PlayerWindow};
use riina_core::Playback;
use riina_mpv::CommandSender;
use slint::ComponentHandle;
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Windowed,
    Fullscreen,
    Music,
}

impl Mode {
    fn current(app: &PlayerWindow) -> Self {
        if app.get_fullscreen() {
            Self::Fullscreen
        } else if app.music_mode_state().get_music_mode() {
            Self::Music
        } else {
            Self::Windowed
        }
    }

    fn fullscreen(active: bool) -> Self {
        if active {
            Self::Fullscreen
        } else {
            Self::Windowed
        }
    }
}

#[derive(Clone, Copy)]
struct Request {
    mode: Mode,
    source: Source,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Window,
    Engine,
}

#[derive(Clone, Copy)]
struct Pending {
    fullscreen: bool,
    source: Source,
    expires: Instant,
}

pub(super) struct Controller {
    app: slint::Weak<PlayerWindow>,
    window: FullscreenWindow,
    music: Rc<automatic_music_mode::Controller>,
    pending: Cell<Option<Pending>>,
    desired: Cell<Option<Request>>,
    engine: engine::FullscreenFlag,
    timer: RepeatingTimer,
    retired: Cell<bool>,
}

pub(super) fn install(
    app: &PlayerWindow,
    host: Option<slint::Weak<NativeVideoHost>>,
    music: &Rc<automatic_music_mode::Controller>,
) -> Rc<Controller> {
    let controller = Rc::new(Controller {
        app: app.as_weak(),
        window: FullscreenWindow::new(app, host),
        music: music.clone(),
        pending: Cell::new(None),
        desired: Cell::new(None),
        engine: engine::FullscreenFlag::default(),
        timer: RepeatingTimer::default(),
        retired: Cell::new(false),
    });
    let target = controller.clone();
    let menu = app.menu_actions();
    menu.on_toggle_fullscreen(move || {
        if let Some(app) = target.app.upgrade() {
            let fullscreen = target.next_mode(&app) != Mode::Fullscreen;
            target.request_fullscreen(&app, fullscreen, Source::Window);
        }
    });
    let target = controller.clone();
    menu.on_request_fullscreen(move |fullscreen| {
        if let Some(app) = target.app.upgrade() {
            target.request_fullscreen(&app, fullscreen, Source::Window);
        }
    });
    let target = controller.clone();
    menu.on_toggle_music_mode(move || {
        if let Some(app) = target.app.upgrade() {
            let mode = if target.next_mode(&app) == Mode::Music {
                Mode::Windowed
            } else {
                Mode::Music
            };
            target.request(
                &app,
                Request {
                    mode,
                    source: Source::Window,
                },
            );
        }
    });
    let target = controller.clone();
    app.on_native_fullscreen_observed(move |fullscreen, finished| {
        if let Some(app) = target.app.upgrade() {
            let transition = if finished {
                NativeTransition::Finished
            } else {
                NativeTransition::Underway
            };
            target.observe(&app, fullscreen, transition);
        }
    });
    controller
}

/// Whether the native window reported the start or the end of a transition.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NativeTransition {
    Underway,
    Finished,
}

impl Controller {
    pub(super) fn bind_engine(&self, commands: CommandSender) {
        self.engine.bind(commands);
    }

    pub(super) fn observe_engine(
        self: &Rc<Self>,
        app: &PlayerWindow,
        current: &Playback,
        previous: Option<&Playback>,
    ) {
        if let Some(enabled) = self.engine.requested(current, previous)
            && self.next_mode(app) != Mode::fullscreen(enabled)
        {
            self.request_fullscreen(app, enabled, Source::Engine);
        }
    }

    pub(super) fn retire(&self) {
        if self.retired.replace(true) {
            return;
        }
        self.timer.stop();
        self.pending.set(None);
        self.desired.set(None);
        self.window.retire();
    }

    fn next_mode(&self, app: &PlayerWindow) -> Mode {
        self.desired
            .get()
            .map(|request| request.mode)
            .or_else(|| {
                self.pending
                    .get()
                    .map(|pending| Mode::fullscreen(pending.fullscreen))
            })
            .unwrap_or_else(|| Mode::current(app))
    }

    fn request_fullscreen(self: &Rc<Self>, app: &PlayerWindow, fullscreen: bool, source: Source) {
        if Mode::current(app) != Mode::Music {
            self.request(
                app,
                Request {
                    mode: Mode::fullscreen(fullscreen),
                    source,
                },
            );
        } else if source == Source::Engine && fullscreen {
            // The compact player keeps presentation ownership until the user
            // returns to the main player. Restore the engine's active mode.
            self.engine.write(app, false);
        }
    }

    fn request(self: &Rc<Self>, app: &PlayerWindow, request: Request) {
        if self.retired.get() {
            return;
        }
        app.control_actions().invoke_activity();
        self.desired.set(Some(request));
        self.drive(app);
    }

    fn drive(self: &Rc<Self>, app: &PlayerWindow) {
        if self.pending.get().is_some() {
            return;
        }
        let Some(request) = self.desired.take() else {
            return;
        };
        match (Mode::current(app), request.mode) {
            (current, desired) if current == desired => {}
            (Mode::Windowed, Mode::Music) | (Mode::Music, Mode::Windowed) => {
                self.music.toggle_manually(app);
            }
            (Mode::Fullscreen, Mode::Music | Mode::Windowed) => {
                if request.mode == Mode::Music {
                    self.desired.set(Some(request));
                }
                self.begin(app, false, request.source);
            }
            (Mode::Windowed, Mode::Fullscreen) => self.begin(app, true, request.source),
            _ => {}
        }
    }

    fn begin(self: &Rc<Self>, app: &PlayerWindow, fullscreen: bool, source: Source) {
        let awaits_confirmation = self.window.awaits_confirmation();
        if awaits_confirmation {
            self.expect(app, fullscreen, source);
        }
        match self.window.request(app, fullscreen) {
            Some(Completion::Immediate) => self.complete(app, fullscreen, source),
            Some(Completion::Desktop) => {}
            None if awaits_confirmation => self.abandon(app),
            None => {
                self.desired.set(None);
                if source == Source::Engine {
                    self.engine.write(app, app.get_fullscreen());
                }
            }
        }
    }

    fn expect(self: &Rc<Self>, app: &PlayerWindow, fullscreen: bool, source: Source) {
        self.pending.set(Some(Pending {
            fullscreen,
            source,
            expires: Instant::now() + Duration::from_secs(5),
        }));
        app.set_entering_fullscreen(fullscreen);
        if !self.timer.running() {
            let weak = Rc::downgrade(self);
            self.timer.start(
                slint::TimerMode::Repeated,
                fullscreen_window::CONFIRMATION_INTERVAL,
                move || {
                    if let Some(controller) = weak.upgrade() {
                        controller.tick();
                    }
                },
            );
        }
    }

    fn tick(self: &Rc<Self>) {
        let Some(app) = self.app.upgrade() else {
            self.timer.stop();
            return;
        };
        if let Some(fullscreen) = self.window.confirmed(app.window()) {
            self.observe(&app, fullscreen, NativeTransition::Finished);
        }
        if self
            .pending
            .get()
            .is_some_and(|pending| Instant::now() >= pending.expires)
        {
            self.abandon(&app);
        }
    }

    fn observe(
        self: &Rc<Self>,
        app: &PlayerWindow,
        fullscreen: bool,
        transition: NativeTransition,
    ) {
        if self.retired.get() {
            return;
        }
        let pending = self
            .pending
            .get()
            .filter(|pending| pending.fullscreen == fullscreen);
        let source = pending.map_or(Source::Window, |pending| pending.source);
        if transition == NativeTransition::Underway {
            self.expect(app, fullscreen, source);
            return;
        }
        self.complete(app, fullscreen, source);
    }

    fn complete(self: &Rc<Self>, app: &PlayerWindow, fullscreen: bool, source: Source) {
        if self
            .pending
            .get()
            .is_some_and(|pending| pending.fullscreen == fullscreen)
        {
            self.clear_pending(app);
        }
        if app.get_fullscreen() != fullscreen {
            publish(app, fullscreen);
            if source == Source::Window
                && self
                    .desired
                    .get()
                    .is_none_or(|request| request.source == Source::Window)
            {
                self.engine.write(app, fullscreen);
            }
        }
        self.drive(app);
        let repair = if self.allows_repair(app) {
            GeometryRepair::Allowed
        } else {
            GeometryRepair::Withheld
        };
        self.window
            .geometry_observed(app.window(), fullscreen, repair);
    }

    fn allows_repair(&self, app: &PlayerWindow) -> bool {
        !self.retired.get()
            && app.get_fullscreen()
            && self.pending.get().is_none_or(|pending| pending.fullscreen)
    }

    fn clear_pending(&self, app: &PlayerWindow) {
        self.pending.set(None);
        self.timer.stop();
        app.set_entering_fullscreen(false);
    }

    fn abandon(&self, app: &PlayerWindow) {
        let rejected_engine_request = self
            .pending
            .get()
            .is_some_and(|pending| pending.source == Source::Engine);
        self.clear_pending(app);
        self.desired.set(None);
        if rejected_engine_request {
            self.engine.write(app, app.get_fullscreen());
        }
        if !app.get_fullscreen() {
            reapply_windowed_media_size(app);
        }
        crate::diagnostics::notice(app, "The desktop did not complete the fullscreen change");
    }
}

fn publish(app: &PlayerWindow, fullscreen: bool) {
    let crop = app.crop_state();
    let was_editing = crop.get_crop_editing();
    if was_editing {
        crop.invoke_finish_custom_crop(false);
    }
    app.set_fullscreen(fullscreen);
    if !fullscreen {
        reapply_windowed_media_size(app);
    }
    app.window().request_redraw();
    app.invoke_window_mode_confirmed(riina_ui::PlayerWindowMode::Fullscreen, fullscreen);
    let preferences = app.player_preferences();
    let playback_policy = if fullscreen {
        preferences.get_play_when_entering_fullscreen()
    } else {
        preferences.get_pause_when_leaving_fullscreen()
    };
    // Leaving the crop editor can restore the pre-edit pause state through the
    // engine queue. Apply the window policy after it even if the snapshot is paused.
    if app.get_loaded()
        && (app.get_paused() == fullscreen || (was_editing && !crop.get_crop_editing()))
        && playback_policy
    {
        app.control_actions().invoke_set_paused(!fullscreen);
    }
    if fullscreen && app.get_picture_in_picture_active() {
        app.menu_actions().invoke_toggle_picture_in_picture();
    }
}

fn reapply_windowed_media_size(app: &PlayerWindow) {
    let music = app.music_mode_state();
    app.invoke_request_media_window_resize(!music.get_music_mode_is_audio());
}

pub(super) fn probe_after_window_event(
    controller: Rc<Controller>,
) -> impl Fn(&slint::winit_030::winit::event::WindowEvent) + 'static {
    let weak = Rc::downgrade(&controller);
    let may_repair = move |app: &PlayerWindow| {
        weak.upgrade()
            .is_some_and(|controller| controller.allows_repair(app))
    };
    move |event| {
        controller
            .window
            .window_event(event, &controller.app, &may_repair);
    }
}
