//! Remember the Welcome window's normal placement between sessions.
use super::auxiliary_frame::{self, Frame, Restore};
use crate::{PlayerWindow, WelcomeWindow};
use slint::{
    ComponentHandle, Timer, TimerMode,
    winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent},
};
use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};

pub(crate) fn show(
    window: &WelcomeWindow,
    owner: &PlayerWindow,
) -> Result<(), slint::PlatformError> {
    let path = crate::platform::preferences_path()
        .ok()
        .map(|path| path.with_file_name("welcome-frame.json"));
    let saved = path.as_deref().and_then(Frame::load);
    crate::platform::show_window(window)?;
    auxiliary_frame::place_then(
        window,
        saved,
        Some(owner),
        Restore::Position,
        move |window| {
            if let Some(path) = path {
                Placement::observe(window, path, saved);
            }
        },
    );
    Ok(())
}

struct Placement {
    path: PathBuf,
    saved: Cell<Option<Frame>>,
    pending: Cell<Option<Frame>>,
    timer: Timer,
}

impl Placement {
    fn observe(window: &WelcomeWindow, path: PathBuf, saved: Option<Frame>) {
        let placement = Rc::new(Self {
            path,
            saved: Cell::new(saved),
            pending: Cell::new(None),
            timer: Timer::default(),
        });
        window.window().on_winit_window_event(move |window, event| {
            match event {
                WindowEvent::Moved(_) if window.is_visible() => {
                    if let Some(frame) = Frame::capture(window).filter(|frame| frame.has_position())
                    {
                        placement.pending.set(Some(frame));
                        let placement_ref = Rc::downgrade(&placement);
                        placement.timer.start(
                            TimerMode::SingleShot,
                            Duration::from_millis(250),
                            move || {
                                if let Some(placement) = placement_ref.upgrade() {
                                    placement.save_pending();
                                }
                            },
                        );
                    }
                }
                WindowEvent::CloseRequested => placement.save_pending(),
                _ => {}
            }
            EventResult::Propagate
        });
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
            Err(error) => crate::diagnostics::warn!("Could not save Welcome placement: {error}"),
        }
    }
}

impl Drop for Placement {
    fn drop(&mut self) {
        self.save_pending();
    }
}
