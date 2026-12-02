use objc2::MainThreadMarker;
use objc2_app_kit::NSView;
use objc2_foundation::NSPoint;
use riina_core::{window_aspect::PixelSize, window_resize::ScreenRect};
use slint::winit_030::winit::{
    dpi::{LogicalPosition, LogicalSize},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

pub(in crate::platform) fn content_view(window: &Window) -> Option<&NSView> {
    MainThreadMarker::new()?;
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: the UI-thread window handle lends a live AppKit view for the window's lifetime.
    Some(unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() })
}

pub(in crate::platform) fn work_area(window: &Window) -> Option<ScreenRect> {
    let screen = content_view(window)?.window()?.screen()?;
    let monitor = window.current_monitor()?;
    let origin = monitor.position();
    let scale = window.scale_factor();
    let full = screen.frame();
    let visible = screen.visibleFrame();
    // Cocoa measures from the bottom. Express the inset relative to the
    // same physical display origin that Winit uses for window placement.
    let inset = LogicalPosition::new(
        visible.origin.x - full.origin.x,
        full.origin.y + full.size.height - visible.origin.y - visible.size.height,
    )
    .to_physical::<i32>(scale);
    let size = LogicalSize::new(visible.size.width, visible.size.height).to_physical::<u32>(scale);
    Some(ScreenRect {
        x: origin.x.saturating_add(inset.x),
        y: origin.y.saturating_add(inset.y),
        size: PixelSize {
            width: size.width,
            height: size.height,
        },
    })
}

pub(in crate::platform) fn top_left_point(view: &NSView, window_point: NSPoint) -> (f64, f64) {
    let local = view.convertPoint_fromView(window_point, None);
    let bounds = view.bounds();
    let x = local.x - bounds.origin.x;
    let y = local.y - bounds.origin.y;
    let y = if view.isFlipped() {
        y
    } else {
        bounds.size.height - y
    };
    (x, y)
}
