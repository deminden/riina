//! Keep a new window off the screen until it has been placed.
//!
//! Windows chooses where a window first appears, and its size is only known
//! once it exists. A cloaked window is laid out, drawn and activated like any
//! other, so it can be moved and resized before anyone sees it.
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};
use std::{cell::Cell, rc::Rc};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
use windows::core::BOOL;

/// Conceals the native window that a component is about to show.
pub(crate) struct Curtain<W: ComponentHandle> {
    window: slint::Weak<W>,
    open: Rc<Cell<bool>>,
}

impl<W: ComponentHandle + 'static> Curtain<W> {
    /// A window that is already on the screen stays as it is.
    pub(crate) fn close(window: &W) -> Self {
        let open = Rc::new(Cell::new(false));
        let shown = window
            .window()
            .with_winit_window(|native| native.is_visible() != Some(false));
        if shown == Some(false) {
            set_cloaked(window.window(), true);
        } else if shown.is_none() {
            let weak = window.as_weak();
            let state = open.clone();
            // Slint draws once between creating a window and showing it. A
            // window with its own observer appears where Windows puts it.
            let _ = window.window().set_rendering_notifier(move |event, _| {
                if matches!(event, slint::RenderingState::RenderingSetup)
                    && !state.get()
                    && let Some(window) = weak.upgrade()
                {
                    set_cloaked(window.window(), true);
                }
            });
        }
        Self {
            window: window.as_weak(),
            open,
        }
    }
}

impl<W: ComponentHandle> Drop for Curtain<W> {
    fn drop(&mut self) {
        self.open.set(true);
        if let Some(window) = self.window.upgrade() {
            set_cloaked(window.window(), false);
        }
    }
}

pub(super) fn set_cloaked(window: &slint::Window, cloaked: bool) {
    let Some(hwnd) = window
        .with_winit_window(super::window_position::hwnd)
        .flatten()
    else {
        return;
    };
    let value = BOOL::from(cloaked);
    // SAFETY: the handle belongs to this live window, and DWM copies the BOOL.
    if let Err(error) = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            (&raw const value).cast(),
            size_of::<BOOL>() as u32,
        )
    } {
        crate::diagnostics::warn!("Could not change whether a new window is shown: {error}");
    }
}
