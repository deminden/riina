//! Remember auxiliary window frames that belong to an application profile.
use super::auxiliary_frame::{self, Frame, Restore};
use crate::{PlayerWindow, PreferencesWindow, WelcomeWindow};
use slint::{
    ComponentHandle, Timer, TimerMode,
    winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent},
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
    show(window, Some(owner), path, Restore::Position)
}

pub(crate) fn show_settings(
    window: &PreferencesWindow,
    owner: Option<&PlayerWindow>,
    preferences: &Path,
) -> Result<(), slint::PlatformError> {
    show(
        window,
        owner,
        Some(preferences.with_file_name("settings-frame.json")),
        Restore::Bounds,
    )
}

fn show(
    window: &(impl ComponentHandle + 'static),
    owner: Option<&PlayerWindow>,
    path: Option<PathBuf>,
    restore: Restore,
) -> Result<(), slint::PlatformError> {
    let was_visible = window.window().is_visible();
    crate::platform::show_window(window)?;
    if !was_visible {
        let placement = path.map(Placement::shared);
        let frame = placement.as_ref().and_then(|state| state.latest());
        auxiliary_frame::place_then(window, frame, owner, restore, move |window| {
            if let Some(placement) = placement {
                placement.observe(window.window(), restore);
            }
        });
    }
    Ok(())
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

    fn observe(self: Rc<Self>, window: &slint::Window, restore: Restore) {
        window.on_winit_window_event(move |window, event| {
            match event {
                WindowEvent::Moved(_) if window.is_visible() => self.sample(window, restore),
                WindowEvent::Resized(_) if restore == Restore::Bounds && window.is_visible() => {
                    self.sample(window, restore);
                }
                WindowEvent::CloseRequested => self.save_pending(),
                _ => {}
            }
            EventResult::Propagate
        });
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
