//! Remember auxiliary window frames that belong to an application profile.
use super::auxiliary_frame::{self, Frame, Restore};
use crate::{PlayerWindow, PreferencesWindow, WelcomeWindow};
use slint::{
    ComponentHandle, Timer, TimerMode,
    winit_030::{
        EventResult, WinitWindowAccessor,
        winit::{
            dpi::PhysicalPosition,
            event::{ElementState, TouchPhase, WindowEvent},
        },
    },
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    time::Duration,
};

pub(crate) fn show_welcome(
    window: &WelcomeWindow,
    owner: &PlayerWindow,
) -> Result<(), slint::PlatformError> {
    let path = crate::platform::preferences_path()
        .ok()
        .map(|path| path.with_file_name("welcome-frame.json"));
    let frame = path.map(Placement::shared).and_then(|state| state.latest());
    // Slint has usually created this window already, so it can only stay out of
    // sight until it is in place when that starts before it is shown.
    auxiliary_frame::place_then(window, frame, Some(owner), Restore::Position, |_| ());
    crate::platform::show_window(window)
}

pub(crate) fn welcome_observer(
    preferences: &Path,
) -> impl Fn(&slint::Window, &WindowEvent) + 'static {
    let placement = Placement::shared(preferences.with_file_name("welcome-frame.json"));
    move |window, event| placement.handle_event(window, event, Restore::Position)
}

pub(crate) fn show_settings(
    window: &PreferencesWindow,
    owner: Option<&PlayerWindow>,
    preferences: &Path,
) -> Result<(), slint::PlatformError> {
    let was_visible = window.window().is_visible();
    crate::platform::show_window(window)?;
    if !was_visible {
        let placement = Placement::shared(preferences.with_file_name("settings-frame.json"));
        auxiliary_frame::place_then(
            window,
            placement.latest(),
            owner,
            Restore::Bounds,
            move |window| {
                #[cfg(not(target_os = "linux"))]
                if let Some(theme) = window
                    .window()
                    .with_winit_window(|native| native.theme())
                    .flatten()
                {
                    crate::appearance_preferences::apply_settings_desktop_theme(window, theme);
                }
                #[cfg(target_os = "windows")]
                {
                    let settings = window.as_weak();
                    window.on_settings_retains_native_focus(move || {
                        settings.upgrade().is_some_and(|settings| {
                            crate::platform::settings_has_native_keyboard_focus(settings.window())
                        })
                    });
                }
                let settings = window.as_weak();
                let cursor = Cell::new(None);
                window.window().on_winit_window_event(move |window, event| {
                    placement.handle_event(window, event, Restore::Bounds);
                    if let Some(settings) = settings.upgrade() {
                        observe_settings_window(&settings, &cursor, event);
                    }
                    EventResult::Propagate
                });
            },
        );
    }
    Ok(())
}

fn observe_settings_window(
    settings: &PreferencesWindow,
    cursor: &Cell<Option<PhysicalPosition<f64>>>,
    event: &WindowEvent,
) {
    let press = match event {
        #[cfg(not(target_os = "linux"))]
        WindowEvent::ThemeChanged(theme) => {
            crate::appearance_preferences::apply_settings_desktop_theme(settings, *theme);
            None
        }
        WindowEvent::CursorMoved { position, .. } => {
            cursor.set(Some(*position));
            None
        }
        WindowEvent::Focused(active) => {
            settings.set_settings_window_active(*active);
            None
        }
        // The toolkit uses the last motion position for button events too.
        WindowEvent::MouseInput {
            state: ElementState::Pressed,
            ..
        } => cursor.get(),
        WindowEvent::Touch(touch) if touch.phase == TouchPhase::Started => Some(touch.location),
        _ => None,
    };
    if let Some(position) = press {
        let logical = position.to_logical::<f32>(f64::from(settings.window().scale_factor()));
        settings.invoke_settings_pointer_pressed(logical.x, logical.y);
    }
}

thread_local! {
    // Multiple player-owned Settings windows can write the same file.
    // One debounce per file preserves the order of native move and resize events.
    static PLACEMENTS: RefCell<HashMap<PathBuf, Weak<Placement>>> = RefCell::default();
}

struct Placement {
    path: PathBuf,
    saved: Cell<Option<Frame>>,
    pending: Cell<Option<Frame>>,
    timer: Timer,
}

impl Placement {
    fn shared(path: PathBuf) -> Rc<Self> {
        PLACEMENTS.with_borrow_mut(|placements| {
            if let Some(existing) = placements.get(&path).and_then(Weak::upgrade) {
                return existing;
            }
            placements.retain(|_, state| state.strong_count() != 0);
            let placement = Rc::new(Self {
                saved: Cell::new(Frame::load(&path)),
                path: path.clone(),
                pending: Cell::new(None),
                timer: Timer::default(),
            });
            placements.insert(path, Rc::downgrade(&placement));
            placement
        })
    }

    fn latest(&self) -> Option<Frame> {
        self.pending.get().or(self.saved.get())
    }

    fn handle_event(
        self: &Rc<Self>,
        window: &slint::Window,
        event: &WindowEvent,
        restore: Restore,
    ) {
        match event {
            WindowEvent::Moved(_) if window.is_visible() => self.sample(window, restore),
            WindowEvent::Resized(_) if restore == Restore::Bounds && window.is_visible() => {
                self.sample(window, restore);
            }
            WindowEvent::CloseRequested => self.save_pending(),
            _ => {}
        }
    }

    fn sample(self: &Rc<Self>, window: &slint::Window, restore: Restore) {
        let Some(frame) = Frame::capture(window)
            .filter(|frame| restore == Restore::Bounds || frame.has_position())
        else {
            return;
        };
        if self.latest() == Some(frame) {
            return;
        }
        self.pending.set(Some(frame));
        let placement = Rc::downgrade(self);
        self.timer.start(
            TimerMode::SingleShot,
            Duration::from_millis(250),
            move || {
                if let Some(placement) = placement.upgrade() {
                    placement.save_pending();
                }
            },
        );
    }

    fn save_pending(&self) {
        let Some(frame) = self
            .pending
            .get()
            .filter(|frame| Some(*frame) != self.saved.get())
        else {
            return;
        };
        match frame.save(&self.path) {
            Ok(()) => self.saved.set(Some(frame)),
            Err(error) => {
                crate::diagnostics::warn!("Could not save auxiliary window frame: {error}")
            }
        }
    }
}

impl Drop for Placement {
    fn drop(&mut self) {
        self.save_pending();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_either_settings_window_saves_the_latest_shared_frame()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = riina_test_support::TempDir::new("settings-frame")?;
        let path = directory.path().join("settings-frame.json");
        let first = Placement::shared(path.clone());
        let second = Placement::shared(path.clone());
        let welcome = Placement::shared(directory.path().join("welcome-frame.json"));
        let moved: Frame = serde_json::from_str(
            r#"{"logical_width":700,"logical_height":620,"outer_position":[100,40]}"#,
        )?;
        let resized: Frame = serde_json::from_str(
            r#"{"logical_width":940,"logical_height":650,"outer_position":[100,40]}"#,
        )?;

        first.pending.set(Some(moved));
        second.pending.set(Some(resized));
        first.save_pending();

        assert_eq!(Frame::load(&path), Some(resized));
        assert_eq!(welcome.latest(), None);
        Ok(())
    }
}
