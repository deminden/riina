//! Bind the Windows shell media session to the real player toplevel.
mod actions;
mod events;
mod registration;
mod suspend;
mod taskbar;
mod thumbnail;

use super::{
    CommandSender, DESKTOP_REFRESH_INTERVAL, NativeVideoHost, PlaybackStore, PlayerWindow,
    pause_for_suspend,
};
use crate::platform::{active_poll::ActivePoll, inactive_playback, player_thumbnails::Samples};
use ::windows::Win32::Foundation::HWND;
use registration::Registration;
use riina_core::sync::lock;
use slint::{
    ComponentHandle, Weak,
    winit_030::{
        WinitWindowAccessor,
        winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
    },
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(crate) struct SystemMediaSession {
    monitor: Rc<Monitor>,
    focus: RefCell<Option<inactive_playback::Registration>>,
}

struct Monitor {
    app: Weak<PlayerWindow>,
    latest: PlaybackStore,
    native_host: Option<Weak<NativeVideoHost>>,
    poll: ActivePoll,
    sender: RefCell<Option<CommandSender>>,
    registration: RefCell<Option<Registration>>,
    suspend: RefCell<Option<suspend::Registration>>,
    taskbar: RefCell<Option<taskbar::Buttons>>,
    timeline: RefCell<Option<Samples>>,
    suspend_attempted: Cell<bool>,
    failed: Cell<bool>,
}

impl SystemMediaSession {
    pub(crate) fn new(
        app: &PlayerWindow,
        latest: PlaybackStore,
        native_host: Option<Weak<NativeVideoHost>>,
    ) -> Self {
        let focus = inactive_playback::Registration::new(app, native_host.clone(), latest.clone());
        let monitor = Rc::new(Monitor {
            app: app.as_weak(),
            latest,
            native_host,
            poll: ActivePoll::default(),
            sender: RefCell::default(),
            registration: RefCell::default(),
            suspend: RefCell::default(),
            taskbar: RefCell::default(),
            timeline: RefCell::default(),
            suspend_attempted: Cell::default(),
            failed: Cell::default(),
        });
        let weak = Rc::downgrade(&monitor);
        app.on_system_media_observation_changed(move || {
            if let Some(monitor) = weak.upgrade() {
                monitor.wake();
            }
        });
        Self {
            monitor,
            focus: RefCell::new(Some(focus)),
        }
    }

    pub(crate) fn bind(&self, sender: &CommandSender) {
        if let Some(focus) = self.focus.borrow().as_ref() {
            focus.bind(sender);
        }
        self.monitor.sender.replace(Some(sender.clone()));
        self.monitor.wake();
    }

    pub(crate) fn prepare_to_close(&self) {
        self.monitor.poll.stop();
        self.monitor.sender.take();
        self.monitor.registration.take();
        self.monitor.suspend.take();
        self.monitor.taskbar.take();
        self.focus.take();
        self.monitor.timeline.take();
    }

    pub(super) fn store_timeline_samples(&self, samples: &Samples) {
        self.monitor.timeline.replace(Some(samples.clone()));
    }
}

impl Monitor {
    fn wake(self: &Rc<Self>) {
        if self.sender.borrow().is_none() {
            return;
        }
        let weak = Rc::downgrade(self);
        self.poll.start_if_idle(DESKTOP_REFRESH_INTERVAL, move || {
            weak.upgrade()
                .is_some_and(|monitor| monitor.refresh())
                .then_some(DESKTOP_REFRESH_INTERVAL)
        });
    }

    fn refresh(&self) -> bool {
        let Some(window) = self.app.upgrade() else {
            return false;
        };
        if !self.ensure_suspend_observer(&window) {
            return true;
        }
        let preferences = window.player_preferences();
        let mut registration = self.registration.borrow_mut();
        if !window.get_loaded() || !preferences.get_key_binding_use_system_media_controls() {
            registration.take();
            self.show_taskbar_buttons(&window, None);
            self.failed.set(false);
            return false;
        }
        if self.failed.get() {
            return false;
        }
        if registration.is_none() {
            let Some(handle) = owning_hwnd(&window, self.native_host.as_ref()) else {
                return true;
            };
            let Some(sender) = self.sender.borrow().clone() else {
                return false;
            };
            match Registration::open(handle, self.app.clone(), self.latest.clone(), sender) {
                Ok(open) => {
                    self.attach_taskbar_buttons(handle, &open);
                    *registration = Some(open);
                }
                Err(error) => {
                    crate::diagnostics::warn!("Could not register Windows media controls: {error}");
                    self.failed.set(true);
                    return false;
                }
            }
        }
        let Some(open) = registration.as_mut() else {
            return false;
        };
        let playback = lock(&self.latest).clone();
        let result = open.synchronize(
            &playback,
            self.timeline.borrow().as_ref(),
            preferences.get_thumbnail_preview_enabled(),
        );
        if let Err(error) = result {
            crate::diagnostics::warn!("Could not update Windows media controls: {error}");
            registration.take();
            self.show_taskbar_buttons(&window, None);
            self.failed.set(true);
            return false;
        }
        self.show_taskbar_buttons(&window, open.transport());
        true
    }

    fn attach_taskbar_buttons(&self, handle: HWND, registration: &Registration) {
        let mut taskbar = self.taskbar.borrow_mut();
        if taskbar.is_none() {
            match taskbar::Buttons::attach(handle) {
                Ok(buttons) => *taskbar = Some(buttons),
                Err(error) => crate::diagnostics::warn!("Could not add taskbar buttons: {error}"),
            }
        }
        if let Some(buttons) = taskbar.as_ref() {
            let destination = registration.destination();
            buttons.on_press(move |action| destination.post(action));
        }
    }

    fn show_taskbar_buttons(&self, app: &PlayerWindow, transport: Option<taskbar::Transport>) {
        let mut taskbar = self.taskbar.borrow_mut();
        if let Some(Err(error)) = taskbar.as_ref().map(|buttons| buttons.show(app, transport)) {
            crate::diagnostics::warn!("Could not update the taskbar buttons: {error}");
            taskbar.take();
        }
    }

    fn ensure_suspend_observer(&self, app: &PlayerWindow) -> bool {
        if self.suspend_attempted.get() {
            return true;
        }
        let Some(handle) = owning_hwnd(app, self.native_host.as_ref()) else {
            return false;
        };
        self.suspend_attempted.set(true);
        match suspend::Registration::open(handle, self.app.clone(), self.latest.clone()) {
            Ok(open) => *self.suspend.borrow_mut() = Some(open),
            Err(error) => {
                crate::diagnostics::warn!("Could not observe Windows sleep notifications: {error}")
            }
        }
        true
    }
}

fn owning_hwnd(app: &PlayerWindow, native_host: Option<&Weak<NativeVideoHost>>) -> Option<HWND> {
    let host = native_host.and_then(Weak::upgrade);
    let owner = host
        .as_ref()
        .map_or_else(|| app.window(), ComponentHandle::window);
    owner
        .with_winit_window(|native| match native.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as _)),
            _ => None,
        })
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use i_slint_backend_testing::mock_elapsed_time;

    #[test]
    fn media_polling_sleeps_when_idle_and_wakes_for_controls() {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        let preferences = app.player_preferences();
        preferences.set_key_binding_use_system_media_controls(true);
        let session = SystemMediaSession::new(&app, PlaybackStore::default(), None);
        // This backend has no HWND for the independent power observer.
        session.monitor.suspend_attempted.set(true);
        let (sender, _engine) = CommandSender::recording(4);
        session.bind(&sender);
        let tick = || {
            slint::platform::update_timers_and_animations();
            mock_elapsed_time(DESKTOP_REFRESH_INTERVAL);
        };
        tick();
        assert!(!session.monitor.poll.is_running());

        app.set_loaded(true);
        tick();
        assert!(session.monitor.poll.is_running());

        preferences.set_key_binding_use_system_media_controls(false);
        tick();
        assert!(!session.monitor.poll.is_running());

        preferences.set_key_binding_use_system_media_controls(true);
        tick();
        assert!(session.monitor.poll.is_running());

        session.prepare_to_close();
        tick();
        assert!(!session.monitor.poll.is_running());
    }
}
