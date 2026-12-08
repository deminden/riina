//! Apply initial media geometry to the platform's accepted window frame.

use super::{MediaGeometry, WindowTarget, can_resize_window, with_target_window};
use crate::{
    PlayerWindow,
    platform::window_sizing::{self, ResizeAnchor},
};
use riina_core::{
    window_aspect::PixelSize,
    window_resize::{
        InitialGeometry, InitialPosition, ScreenPoint, ScreenRect, centered_window_placement,
        initial_content_size, initial_placement, initial_screen_position,
    },
};
use slint::{ComponentHandle, PhysicalPosition, PhysicalSize, winit_030::WinitWindowAccessor};
use std::time::Duration;

#[derive(Clone, Copy)]
pub(super) struct PendingPosition {
    client: PixelSize,
    screen: ScreenRect,
    anchor: Option<InitialPosition>,
}

pub(super) fn apply(
    window: &slint::Window,
    overlay: Option<&slint::Window>,
    base: PixelSize,
    minimum: PixelSize,
    maximum: Option<PixelSize>,
    geometry: InitialGeometry,
    source: &MediaGeometry,
) -> Option<PixelSize> {
    let aspect = f64::from(base.width) / f64::from(base.height);
    let scale = f64::from(window.scale_factor());
    // The full work area controls position. The smaller content limit used
    // for the video target would shift the center toward the top edge.
    let screen = if crate::platform::capabilities().places_windows_in_work_area {
        window_sizing::work_area(window)
    } else {
        window_sizing::desktop_bounds(window)
    };
    let client_limit =
        maximum.filter(|_| crate::platform::capabilities().places_windows_in_work_area);
    let Some((screen, placement)) = screen.and_then(|screen| {
        Some((
            screen,
            initial_placement(base, aspect, scale, screen, minimum, client_limit, geometry)?,
        ))
    }) else {
        let size = initial_content_size(
            base,
            aspect,
            scale,
            None,
            minimum,
            client_limit,
            geometry.size,
        )?;
        window.set_size(PhysicalSize::new(size.width, size.height));
        window.request_redraw();
        return Some(size);
    };
    let anchor = geometry
        .position
        .map_or(ResizeAnchor::ScreenCenter, ResizeAnchor::InitialPosition);
    let positioned = window_sizing::resize_native_content(window, placement.size, anchor, overlay)
        .is_some_and(|result| result.is_ok());
    if !positioned {
        if window.with_winit_window(|native| native.outer_position().is_ok()) == Some(true) {
            let anchor = match anchor {
                ResizeAnchor::InitialPosition(anchor) => Some(anchor),
                _ => None,
            };
            source.0.initial_position.set(Some(PendingPosition {
                client: placement.size,
                screen,
                anchor,
            }));
        }
        window.set_size(PhysicalSize::new(
            placement.size.width,
            placement.size.height,
        ));
    }
    window.request_redraw();
    if positioned {
        return window.with_winit_window(|native| {
            let size = native.inner_size();
            PixelSize {
                width: size.width,
                height: size.height,
            }
        });
    }
    Some(placement.size)
}

pub(super) fn confirm_position(
    app: &PlayerWindow,
    target: &WindowTarget,
    media: &MediaGeometry,
    size: PixelSize,
) {
    let Some(position) = media.0.initial_position.get().filter(|position| {
        position.client.width.abs_diff(size.width) <= 1
            && position.client.height.abs_diff(size.height) <= 1
    }) else {
        return;
    };
    media.0.initial_position.set(None);
    let generation = media.generation();
    let app = app.as_weak();
    let target = target.clone();
    let media = media.clone();
    // X11 can clamp a position request against the previous frame until
    // the size configure has reached the window manager and toolkit.
    slint::Timer::single_shot(Duration::ZERO, move || {
        let Some(app) = app
            .upgrade()
            .filter(|app| app.get_loaded() && media.generation() == generation)
        else {
            return;
        };
        with_target_window(&target, &app, |window| {
            if can_resize_window(&app, window)
                && let Some(frame) = window_sizing::initial_frame_size(window, size)
                && let Some(ScreenPoint { x, y }) =
                    position.resolve(frame, f64::from(window.scale_factor()))
            {
                window.set_position(PhysicalPosition::new(x, y));
            }
        });
    });
}

impl PendingPosition {
    fn resolve(self, frame: PixelSize, scale: f64) -> Option<ScreenPoint> {
        if let Some(anchor) = self.anchor {
            initial_screen_position(frame, scale, self.screen, anchor)
        } else {
            let margin = (24.0 * scale).round() as u32;
            centered_window_placement(frame, self.screen, margin).map(|placement| ScreenPoint {
                x: placement.x,
                y: placement.y,
            })
        }
    }
}
