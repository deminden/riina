//! Platform placement and resize operations shared by window-aspect policy.
use crate::{NativeVideoHost, PlayerWindow};
use riina_core::{window_aspect::PixelSize, window_resize::ScreenRect};
use slint::winit_030::{
    WinitWindowAccessor,
    winit::{monitor::MonitorHandle, window::Window},
};

mod configure;
#[cfg(target_os = "linux")]
pub(crate) use super::unix::compact_resize::WorkAreaWatch;
pub(crate) use configure::ResizeRequests;

pub(crate) const USES_NATIVE_RESIZE_FILTER: bool = cfg!(target_os = "windows");

pub(crate) fn is_restored(native: &Window) -> bool {
    #[cfg(windows)]
    let maximized = super::windows::window_position::is_maximized(native)
        .unwrap_or_else(|| native.is_maximized());
    #[cfg(not(windows))]
    let maximized = native.is_maximized();
    !maximized && native.is_minimized() != Some(true)
}

#[cfg(windows)]
pub(crate) fn auxiliary_work_area(
    native: &slint::winit_030::winit::window::Window,
    position: Option<[i32; 2]>,
) -> Option<riina_core::window_resize::ScreenRect> {
    use super::windows::window_position::{work_area, work_area_near_point};
    position
        .and_then(|[x, y]| work_area_near_point(x.saturating_add(64), y.saturating_add(20)))
        .or_else(|| work_area(native))
}

#[derive(Clone, Copy)]
pub(crate) enum ResizeAnchor {
    WindowCenter,
    ScreenCenter,
    #[cfg(target_os = "windows")]
    TopLeft {
        offset_y: i32,
    },
    InitialPosition(riina_core::window_resize::InitialPosition),
}

pub(crate) fn disable_plugin_window_animation(window: &slint::Window) {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    window.with_winit_window(|window| {
        use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = window.window_handle() else {
            return;
        };
        #[cfg(target_os = "windows")]
        if let RawWindowHandle::Win32(handle) = handle.as_raw() {
            use windows::Win32::{
                Foundation::HWND,
                Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute},
            };
            let disabled = 1_i32;
            // SAFETY: the borrowed HWND is live and DWM reads a BOOL of this size.
            let _ = unsafe {
                DwmSetWindowAttribute(
                    HWND(handle.hwnd.get() as *mut _),
                    DWMWA_TRANSITIONS_FORCEDISABLED,
                    (&raw const disabled).cast(),
                    size_of::<i32>() as u32,
                )
            };
        }
        #[cfg(target_os = "macos")]
        if let RawWindowHandle::AppKit(handle) = handle.as_raw() {
            use objc2_app_kit::{NSView, NSWindowAnimationBehavior};
            // SAFETY: Winit's borrowed handle points to the live NSView on the UI thread.
            let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
            if let Some(window) = view.window() {
                window.setAnimationBehavior(NSWindowAnimationBehavior::None);
            }
        }
    });
    // Unused on this target.
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let _ = window;
}

/// A platform that resizes synchronously can keep its owner and overlays aligned.
#[cfg(target_os = "windows")]
pub(crate) fn resize_native_content(
    window: &slint::Window,
    target: PixelSize,
    anchor: ResizeAnchor,
    overlay: Option<&slint::Window>,
) -> Option<Result<(), String>> {
    let resize_content = super::windows::window_geometry::resize_content;
    Some(
        window
            .with_winit_window(|native| {
                if let Some(overlay) = overlay {
                    overlay.with_winit_window(|overlay| {
                        resize_content(native, target, anchor, Some(overlay))
                    })
                } else {
                    Some(resize_content(native, target, anchor, None))
                }
            })
            .flatten()
            .map(|resized| resized.map_err(String::from))
            .unwrap_or_else(|| Err("Could not access the player window".into())),
    )
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn resize_native_content(
    _: &slint::Window,
    _: PixelSize,
    _: ResizeAnchor,
    _: Option<&slint::Window>,
) -> Option<Result<(), String>> {
    None
}

pub(crate) fn resize_compact_content(
    window: &slint::Window,
    target: PixelSize,
    offset_y: i32,
    overlay: Option<&slint::Window>,
) {
    #[cfg(target_os = "windows")]
    if resize_native_content(window, target, ResizeAnchor::TopLeft { offset_y }, overlay)
        .is_some_and(|result| result.is_ok())
    {
        return;
    }
    // Unused on this target.
    #[cfg(not(target_os = "windows"))]
    let _ = overlay;

    // Wayland supplies no position because the compositor places toplevels.
    let position = compact_content_position(window, target, offset_y);
    window.set_size(slint::PhysicalSize::new(target.width, target.height));
    if let Some(position) = position {
        window.set_position(position);
    }
    // A paused Wayland surface needs a frame to commit the new geometry.
    window.request_redraw();
}

fn compact_content_position(
    window: &slint::Window,
    target: PixelSize,
    offset_y: i32,
) -> Option<slint::PhysicalPosition> {
    use riina_core::window_resize::{ScreenPoint, clamp_position};

    let origin = window
        .with_winit_window(|native| native.outer_position().ok())
        .flatten()?;
    let shifted = ScreenPoint {
        x: origin.x,
        y: origin.y.saturating_add(offset_y),
    };
    let ScreenPoint { x, y } = work_area(window).map_or(shifted, |bounds| {
        let frame = initial_frame_size(window, target).unwrap_or(target);
        clamp_position(shifted, frame, bounds)
    });
    ((x, y) != (origin.x, origin.y)).then_some(slint::PhysicalPosition::new(x, y))
}

#[cfg(target_os = "linux")]
pub(crate) fn fit_compact_position(window: &slint::Window, content: PixelSize) {
    if let Some(position) = compact_content_position(window, content, 0) {
        window.set_position(position);
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn content_limit(window: &slint::Window) -> Option<Option<PixelSize>> {
    Some(
        window
            .with_winit_window(super::windows::window_position::content_work_area)
            .flatten(),
    )
}

#[cfg(target_os = "macos")]
pub(crate) fn content_limit(window: &slint::Window) -> Option<Option<PixelSize>> {
    window.with_winit_window(|native| {
        let visible = super::macos::view::work_area(native)?;
        let border = frame_decorations(native);
        Some(PixelSize {
            width: visible.size.width.saturating_sub(border.width),
            height: visible.size.height.saturating_sub(border.height),
        })
    })
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(crate) fn content_limit(window: &slint::Window) -> Option<Option<PixelSize>> {
    window.with_winit_window(|native| {
        sizing_monitor(native).map(|monitor| {
            let size = monitor.size();
            // winit reports the full display; reserve room for desktop chrome and a small margin.
            PixelSize {
                width: size.width.saturating_mul(96) / 100,
                height: size.height.saturating_mul(90) / 100,
            }
        })
    })
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn compact_content_height_limit(window: &slint::Window) -> Option<u32> {
    let display = work_area(window)?;
    let decorations = initial_frame_size(
        window,
        PixelSize {
            width: 0,
            height: 0,
        },
    )?;
    Some(display.size.height.saturating_sub(decorations.height))
}

pub(crate) fn work_area(window: &slint::Window) -> Option<ScreenRect> {
    #[cfg(target_os = "macos")]
    if let Some(area) = window
        .with_winit_window(super::macos::view::work_area)
        .flatten()
    {
        return Some(area);
    }
    let bounds = desktop_bounds(window)?;
    #[cfg(target_os = "linux")]
    let bounds = window
        .with_winit_window(|native| super::unix::x11_work_area::for_monitor(native, bounds))
        .flatten()
        .unwrap_or(bounds);
    Some(bounds)
}

pub(crate) fn desktop_bounds(window: &slint::Window) -> Option<ScreenRect> {
    super::window_work_area(window).or_else(|| {
        window
            .with_winit_window(|native| {
                let monitor = sizing_monitor(native)?;
                let origin = monitor.position();
                let size = monitor.size();
                Some(ScreenRect {
                    x: origin.x,
                    y: origin.y,
                    size: PixelSize {
                        width: size.width,
                        height: size.height,
                    },
                })
            })
            .flatten()
    })
}

fn sizing_monitor(window: &Window) -> Option<MonitorHandle> {
    window.current_monitor().or_else(|| {
        // Wayland can advertise the output before associating the toplevel
        // with it. A sole output is unambiguous during that interval.
        let mut monitors = window.available_monitors();
        let first = monitors.next()?;
        monitors.next().is_none().then_some(first)
    })
}

#[cfg(target_os = "windows")]
pub(crate) fn initial_frame_size(window: &slint::Window, _: PixelSize) -> Option<PixelSize> {
    // Windows synchronously applies the resize, including any new row in the native menu.
    window.with_winit_window(|native| {
        let outer = native.outer_size();
        PixelSize {
            width: outer.width,
            height: outer.height,
        }
    })
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn initial_frame_size(
    window: &slint::Window,
    content_size: PixelSize,
) -> Option<PixelSize> {
    window.with_winit_window(|native| {
        let border = frame_decorations(native);
        PixelSize {
            width: content_size.width.saturating_add(border.width),
            height: content_size.height.saturating_add(border.height),
        }
    })
}

#[cfg(not(target_os = "windows"))]
fn frame_decorations(native: &Window) -> PixelSize {
    let outer = native.outer_size();
    let client = native.inner_size();
    PixelSize {
        width: outer.width.saturating_sub(client.width),
        height: outer.height.saturating_sub(client.height),
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn resized_frame_size(window: &slint::Window, estimate: PixelSize) -> PixelSize {
    initial_frame_size(window, estimate).unwrap_or(estimate)
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn resized_frame_size(_: &slint::Window, estimate: PixelSize) -> PixelSize {
    estimate
}

pub(crate) struct Guard {
    #[cfg(target_os = "windows")]
    _handler: std::rc::Rc<std::cell::RefCell<Option<super::WindowSizing>>>,
    #[cfg(target_os = "macos")]
    _notifications: super::macos::live_resize::Notifications,
    #[cfg(target_os = "linux")]
    compact_resize: super::unix::compact_resize::ResizeObservation,
}

impl Guard {
    pub(crate) fn observe_scale_change(&self, _app: &PlayerWindow, _window: &slint::Window) {
        #[cfg(target_os = "linux")]
        self.compact_resize.scale_changed(_app, _window);
    }

    pub(crate) fn observe_resize(
        &self,
        _app: &PlayerWindow,
        _window: &slint::Window,
        _size: PixelSize,
    ) {
        #[cfg(target_os = "macos")]
        super::macos::live_resize::preview(_app, _window, _size.height);
        #[cfg(target_os = "linux")]
        self.compact_resize.observe(_app, _window, _size);
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(crate) fn install(_: &PlayerWindow, _: Option<slint::Weak<NativeVideoHost>>) -> Guard {
    Guard {
        #[cfg(target_os = "linux")]
        compact_resize: super::unix::compact_resize::ResizeObservation::default(),
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn install(app: &PlayerWindow, _: Option<slint::Weak<NativeVideoHost>>) -> Guard {
    Guard {
        _notifications: super::macos::live_resize::Notifications::new(app),
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn install(app: &PlayerWindow, host: Option<slint::Weak<NativeVideoHost>>) -> Guard {
    use slint::ComponentHandle;
    use std::{cell::RefCell, rc::Rc};

    let handler = Rc::new(RefCell::new(None));
    let installed = handler.clone();
    let weak = app.as_weak();
    let scheduled = slint::spawn_local(async move {
        let Some(app) = weak.upgrade() else { return };
        let window = if let Some(host) = host {
            let Some(host) = host.upgrade() else { return };
            host.window().winit_window().await
        } else {
            app.window().winit_window().await
        };
        match window
            .map_err(|error| error.to_string())
            .and_then(|window| {
                super::WindowSizing::install(&window, app.as_weak()).map_err(String::from)
            }) {
            Ok(handler) => *installed.borrow_mut() = Some(handler),
            Err(error) => crate::diagnostics::report(&app, error),
        }
    });
    if let Err(error) = scheduled {
        crate::diagnostics::warn!("Could not schedule window sizing setup: {error}");
    }
    Guard { _handler: handler }
}
