//! Recover the normal bounds of an auxiliary window on the current displays.
use crate::PlayerWindow;
use serde::{Deserialize, Serialize};
use slint::{
    ComponentHandle, LogicalSize,
    winit_030::{WinitWindowAccessor, winit::window::Window as NativeWindow},
};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Frame {
    logical_width: f32,
    logical_height: f32,
    outer_position: Option<[i32; 2]>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Restore {
    Bounds,
    Position,
}

pub(super) fn place(
    window: &(impl ComponentHandle + 'static),
    frame: Option<Frame>,
    owner: Option<&PlayerWindow>,
) {
    place_then(window, frame, owner, Restore::Bounds, |_| ());
}

pub(super) fn place_then<W: ComponentHandle + 'static>(
    window: &W,
    frame: Option<Frame>,
    owner: Option<&PlayerWindow>,
    restore: Restore,
    placed: impl FnOnce(&W) + 'static,
) {
    let concealed = crate::platform::conceal_until_placed(window);
    let window = window.as_weak();
    let owner = owner.map(ComponentHandle::as_weak);
    // Fails only after the event loop has closed, when no window is left to update.
    let _ = slint::spawn_local(async move {
        let _concealed = concealed;
        let Some(window) = window.upgrade() else {
            return;
        };
        let Ok(native) = window.window().winit_window().await else {
            return;
        };
        if !window.window().is_visible() {
            return;
        }
        if !frame.is_some_and(|frame| frame.restore(window.window(), &native, restore))
            && let Some(owner) = owner.and_then(|owner| owner.upgrade())
        {
            crate::platform::center_auxiliary_window(&window, &owner);
        }
        placed(&window);
    });
}

fn apply_frame(
    window: &slint::Window,
    position: Option<[i32; 2]>,
    size: LogicalSize,
    restore: Restore,
) -> bool {
    if let Some([x, y]) = position {
        window.set_position(slint::PhysicalPosition::new(x, y));
    }
    if restore == Restore::Bounds {
        window.set_size(size);
    }
    position.is_some()
}

impl Frame {
    pub(super) fn load(path: &Path) -> Option<Self> {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|json| serde_json::from_str::<Self>(&json).ok())
            .filter(|frame| frame.valid_size())
    }

    pub(super) fn save(self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string(&self).map_err(std::io::Error::other)?;
        crate::platform::save_preferences(path, &json)
    }

    pub(super) fn has_position(self) -> bool {
        self.outer_position.is_some()
    }

    pub(super) fn capture(window: &slint::Window) -> Option<Self> {
        window.with_winit_window(Self::capture_native).flatten()
    }

    fn capture_native(native: &NativeWindow) -> Option<Self> {
        if !crate::platform::window_sizing::is_restored(native) {
            return None;
        }
        let size = native.inner_size().to_logical(native.scale_factor());
        let frame = Self {
            logical_width: size.width,
            logical_height: size.height,
            outer_position: native
                .outer_position()
                .ok()
                .map(|position| [position.x, position.y]),
        };
        frame.valid_size().then_some(frame)
    }

    fn restore(self, window: &slint::Window, native: &NativeWindow, restore: Restore) -> bool {
        if !self.valid_size() {
            return false;
        }
        // Wayland leaves placement to its compositor. Restore size there.
        let saved_position = self
            .outer_position
            .filter(|_| native.outer_position().is_ok());
        let monitor_at_position = saved_position.and_then(|position| {
            native.available_monitors().find(|monitor| {
                let origin = monitor.position();
                let size = monitor.size();
                contains_title_bar([origin.x, origin.y], [size.width, size.height], position)
            })
        });
        #[cfg(windows)]
        if monitor_at_position.is_none()
            && let Some(area) =
                crate::platform::window_sizing::auxiliary_work_area(native, saved_position)
        {
            // A private Windows desktop can provide a work area without
            // listing any monitors through the window's enumeration API.
            let position = saved_position.filter(|saved| {
                contains_title_bar(
                    [area.x, area.y],
                    [area.size.width, area.size.height],
                    *saved,
                )
            });
            let scale = native.scale_factor() as f32;
            let size = self.size_within(
                area.size.width as f32 / scale,
                area.size.height as f32 / scale,
            );
            return apply_frame(window, position, size, restore);
        }
        let position = saved_position.filter(|_| monitor_at_position.is_some());
        let monitor = monitor_at_position
            .or_else(|| native.current_monitor())
            .or_else(|| native.primary_monitor())
            .or_else(|| native.available_monitors().next());
        let size = if let Some(monitor) = monitor {
            let display = monitor.size().to_logical::<f32>(monitor.scale_factor());
            self.size_within(display.width, display.height)
        } else {
            LogicalSize::new(self.logical_width, self.logical_height)
        };
        apply_frame(window, position, size, restore)
    }

    pub(super) fn valid_size(self) -> bool {
        positive(self.logical_width) && positive(self.logical_height)
    }

    fn size_within(self, display_width: f32, display_height: f32) -> LogicalSize {
        // Leave room for the window frame and desktop chrome after a display change.
        LogicalSize::new(
            self.logical_width.min((display_width - 24.0).max(1.0)),
            self.logical_height.min((display_height - 48.0).max(1.0)),
        )
    }
}

pub(super) fn positive(value: f32) -> bool {
    value.is_finite() && value > 0.0
}

fn contains_title_bar(origin: [i32; 2], size: [u32; 2], window: [i32; 2]) -> bool {
    // Native borders can sit just outside a display. Check a reachable point
    // inside the title bar and use wide arithmetic for negative coordinates.
    let [x, y] = window.map(i64::from);
    let [left, top] = origin.map(i64::from);
    (left..left + i64::from(size[0])).contains(&(x + 64))
        && (top..top + i64::from(size[1])).contains(&(y + 20))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auxiliary_geometry_survives_negative_displays_and_rejects_removed_ones() {
        let frame = Frame {
            logical_width: 1300.0,
            logical_height: 900.0,
            outer_position: Some([-1605, 0]),
        };
        let saved = frame.outer_position.unwrap();
        assert!(contains_title_bar([-1600, 0], [1600, 900], saved));
        assert!(!contains_title_bar([0, 0], [1200, 750], saved));
        let bounded = frame.size_within(1200.0, 750.0);
        assert_eq!([bounded.width, bounded.height], [1176.0, 702.0]);
    }
}
