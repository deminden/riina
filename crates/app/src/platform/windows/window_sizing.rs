//! Aspect constraints belong to the native user resize gesture, not WM_SIZE.

mod frame;

use crate::platform::PlatformError;
use crate::{PlayerWindow, music_mode_layout};
use frame::{border_at_client_width, frame_size, place_at_drag_edge, size};
use riina_core::{
    window_aspect::{self as policy, PixelSize},
    window_resize::{ScreenPoint, ScreenRect, clamp_position_with_margin},
};
use slint::winit_030::winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{GetClientRect, GetWindowRect, IsWindow, WM_EXITSIZEMOVE, WM_SIZING},
    },
};

const SERVICE: &str = "window sizing";

fn failed(cause: impl std::fmt::Display) -> PlatformError {
    PlatformError::failed(SERVICE, cause)
}

pub(crate) struct WindowSizing {
    hwnd: HWND,
    context: Option<Box<slint::Weak<PlayerWindow>>>,
}

impl WindowSizing {
    pub(crate) fn install(
        window: &Window,
        app: slint::Weak<PlayerWindow>,
    ) -> Result<Self, PlatformError> {
        let handle = window.window_handle().map_err(failed)?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return Err(failed("Window sizing requires a Windows surface"));
        };
        let hwnd = HWND(handle.hwnd.get() as *mut _);
        let context = Box::new(app);
        let pointer = (&*context as *const slint::Weak<PlayerWindow>) as usize;
        // SAFETY: the UI thread owns this stable box until subclass removal.
        if !unsafe { SetWindowSubclass(hwnd, Some(sizing_proc), pointer, pointer) }.as_bool() {
            return Err(failed("Could not install native window sizing"));
        }
        Ok(Self {
            hwnd,
            context: Some(context),
        })
    }
}

impl Drop for WindowSizing {
    fn drop(&mut self) {
        if let Some(context) = self.context.take() {
            let pointer = (&*context as *const slint::Weak<PlayerWindow>) as usize;
            // SAFETY: keep refdata alive through removal from the live HWND.
            let removed =
                unsafe { RemoveWindowSubclass(self.hwnd, Some(sizing_proc), pointer) }.as_bool();
            // SAFETY: IsWindow takes a handle value even if the subclass's window has closed.
            if !removed && unsafe { IsWindow(Some(self.hwnd)) }.as_bool() {
                Box::leak(context);
            }
        }
    }
}

unsafe extern "system" fn sizing_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    refdata: usize,
) -> LRESULT {
    // SAFETY: forward each message through the native subclass chain first,
    // retaining Winit's minimum/increment handling for the drag rectangle.
    let result = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
    if message != WM_EXITSIZEMOVE && (message != WM_SIZING || lparam.0 == 0) {
        return result;
    }
    // SAFETY: WindowSizing owns this weak reference until subclass removal.
    let weak = unsafe { &*(refdata as *const slint::Weak<PlayerWindow>) };
    let Some(app) = weak.upgrade() else {
        return result;
    };
    if message == WM_EXITSIZEMOVE {
        if app.music_mode_state().get_music_mode_live_catalog_height() >= 0.0 {
            // Finish after Windows releases its interactive resize loop. Resizing
            // the host synchronously from the subclass would reenter it.
            let _ = weak.upgrade_in_event_loop(|app| app.invoke_music_mode_resize_finished());
        }
        return result;
    }
    if !app.get_loaded() || app.get_fullscreen() {
        return result;
    }
    let compact = music_mode_layout::can_resize(&app);
    let layout = app.layout_state();
    let aspect = f64::from(app.get_video_display_aspect_ratio());
    let aspect_locked = !layout.get_unlock_window_aspect_ratio()
        && layout.get_edge_to_edge_video()
        && aspect.is_finite()
        && aspect > 0.0;
    let mut outer = RECT::default();
    let mut client = RECT::default();
    // SAFETY: the callback HWND is live and outer is writable.
    if unsafe { GetWindowRect(hwnd, &mut outer) }.is_err() {
        return result;
    }
    // SAFETY: the callback HWND is live and client is writable.
    if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
        return result;
    }
    let client_size = size(client);
    let outer_size = size(outer);
    let border = PixelSize {
        width: outer_size.width.saturating_sub(client_size.width),
        height: outer_size.height.saturating_sub(client_size.height),
    };
    // SAFETY: the sizing callback retains this HWND for the duration of the query.
    let scale = f64::from(unsafe { GetDpiForWindow(hwnd) }.max(96)) / 96.0;
    // SAFETY: WM_SIZING supplies a writable RECT valid for this callback.
    let proposed = unsafe { &mut *(lparam.0 as *mut RECT) };
    if compact {
        constrain_compact(&app, proposed, border, scale, wparam.0);
        return LRESULT(1);
    }
    let minimum = PixelSize {
        width: (285.0 * scale).round() as u32,
        height: (120.0 * scale).round() as u32,
    };
    let proposed_size = size(*proposed);
    if !aspect_locked {
        let client_width = proposed_size
            .width
            .saturating_sub(border.width)
            .max(minimum.width);
        let border = border_at_client_width(hwnd, client_width, border);
        let required = frame_size(minimum, border);
        let frame = PixelSize {
            width: proposed_size.width.max(required.width),
            height: proposed_size.height.max(required.height),
        };
        if frame == proposed_size {
            return result;
        }
        place_at_drag_edge(proposed, frame, wparam.0);
        return LRESULT(1);
    }
    let mut monitor = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the sizing callback supplies the HWND being resized.
    let handle = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    // SAFETY: monitor is writable with cbSize initialized for MONITORINFO.
    if !unsafe { GetMonitorInfoW(handle, &mut monitor) }.as_bool() {
        return result;
    }
    let margin = (24.0 * scale).round() as u32;
    let work = size(monitor.rcWork);
    let maximum = |border: PixelSize| PixelSize {
        width: work.width.saturating_sub(border.width + 2 * margin),
        height: work.height.saturating_sub(border.height + 2 * margin),
    };
    let requested = PixelSize {
        width: proposed_size.width.saturating_sub(border.width),
        height: proposed_size.height.saturating_sub(border.height),
    };
    let Some(target) =
        policy::constrain_resize(client_size, requested, aspect, Some(maximum(border))).and_then(
            |target| policy::bounded_size(target, aspect, minimum, Some(maximum(border))),
        )
    else {
        return result;
    };
    let menu_border = border_at_client_width(hwnd, target.width, border);
    let adjusted =
        policy::bounded_size(target, aspect, minimum, Some(maximum(menu_border))).unwrap_or(target);
    let final_border = if adjusted.width == target.width {
        menu_border
    } else {
        border_at_client_width(hwnd, adjusted.width, border)
    };
    let frame = frame_size(adjusted, final_border);
    place_at_drag_edge(proposed, frame, wparam.0);
    let ScreenPoint { x, y } = clamp_position_with_margin(
        ScreenPoint {
            x: proposed.left,
            y: proposed.top,
        },
        frame,
        ScreenRect {
            x: monitor.rcWork.left,
            y: monitor.rcWork.top,
            size: work,
        },
        margin,
    );
    *proposed = RECT {
        left: x,
        top: y,
        right: x.saturating_add(frame.width as i32),
        bottom: y.saturating_add(frame.height as i32),
    };
    LRESULT(1)
}

fn constrain_compact(
    app: &PlayerWindow,
    proposed: &mut RECT,
    border: PixelSize,
    scale: f64,
    edge: usize,
) {
    let width = music_mode_layout::physical(music_mode_layout::WINDOW_WIDTH, scale);
    let minimum = music_mode_layout::physical(music_mode_layout::base_height(app), scale);
    let height = size(*proposed)
        .height
        .saturating_sub(border.height)
        .max(minimum);
    place_at_drag_edge(
        proposed,
        frame_size(PixelSize { width, height }, border),
        edge,
    );
    music_mode_layout::preview_resize(app, height, scale);
}
