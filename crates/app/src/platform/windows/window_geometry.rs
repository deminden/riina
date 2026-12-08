//! Size the native client, including menu wrapping, without a resize feedback loop.

use crate::platform::window_sizing::ResizeAnchor;
use riina_core::{
    window_aspect::PixelSize,
    window_resize::{ScreenPoint, ScreenRect, clamp_position_with_margin, initial_screen_position},
};
use slint::winit_030::winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use std::hash::{Hash, Hasher};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::ClientToScreen,
    UI::WindowsAndMessaging::{
        BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, EnumChildWindows, GetClientRect,
        GetParent, GetWindowRect, GetWindowTextW, IsWindowVisible, SWP_NOACTIVATE,
        SWP_NOOWNERZORDER, SWP_NOZORDER, SetWindowPos,
    },
};
use windows::core::BOOL;

pub(crate) fn resize_content(
    window: &Window,
    target: PixelSize,
    anchor: ResizeAnchor,
    overlay: Option<&Window>,
) -> Result<(), String> {
    let handle = window.window_handle().map_err(|error| error.to_string())?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err("Window geometry requires a Windows surface".into());
    };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    let overlay = overlay
        .map(|overlay| {
            let handle = overlay.window_handle().map_err(|error| error.to_string())?;
            let RawWindowHandle::Win32(handle) = handle.as_raw() else {
                return Err("Overlay alignment requires a Windows surface".to_owned());
            };
            Ok(HWND(handle.hwnd.get() as *mut _))
        })
        .transpose()?;
    let area =
        super::window_position::work_area(window).ok_or("Could not read the window's work area")?;
    let WindowRects { outer, .. } = rectangles(hwnd)?;
    let origin = match anchor {
        ResizeAnchor::ScreenCenter => (
            i64::from(area.x) * 2 + i64::from(area.size.width),
            i64::from(area.y) * 2 + i64::from(area.size.height),
        ),
        ResizeAnchor::WindowCenter => (
            i64::from(outer.left) + i64::from(outer.right),
            i64::from(outer.top) + i64::from(outer.bottom),
        ),
        ResizeAnchor::TopLeft { .. } | ResizeAnchor::InitialPosition(_) => {
            (i64::from(outer.left), i64::from(outer.top))
        }
    };
    let scale = window.scale_factor();
    let margin = if matches!(anchor, ResizeAnchor::InitialPosition(_)) {
        0
    } else {
        (24.0 * scale).round().max(0.0) as u32
    };
    // AdjustWindowRectEx does not account for menus wrapping into more rows.
    // One native resize establishes the new row count; a second bounded pass
    // uses its measured frame. Both passes retain the original anchor.
    for _ in 0..2 {
        let WindowRects { outer, client } = rectangles(hwnd)?;
        let FrameTarget {
            frame,
            client: accepted_client,
        } = target_dimensions(size(outer), size(client), target, area, margin);
        let (x, y) = match anchor {
            ResizeAnchor::TopLeft { offset_y } => (origin.0, origin.1 + i64::from(offset_y)),
            ResizeAnchor::InitialPosition(position) => {
                let ScreenPoint { x, y } = initial_screen_position(frame, scale, area, position)
                    .ok_or("The initial window position is out of range")?;
                (i64::from(x), i64::from(y))
            }
            ResizeAnchor::WindowCenter | ResizeAnchor::ScreenCenter => (
                (origin.0 - i64::from(frame.width)) / 2,
                (origin.1 - i64::from(frame.height)) / 2,
            ),
        };
        let x = x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let y = y.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let ScreenPoint { x, y } =
            clamp_position_with_margin(ScreenPoint { x, y }, frame, area, margin);
        if outer.left == x && outer.top == y && size(outer) == frame {
            break;
        }
        if let Some(overlay) = overlay {
            defer_resize_surfaces(
                hwnd,
                overlay,
                x,
                y,
                frame,
                accepted_client,
                &visible_mpv_child_windows(hwnd),
            )?;
        } else {
            // SAFETY: the live UI-owned HWND is resized synchronously. Preserve
            // activation and z-order; WM_SIZE updates Winit's observed client size.
            unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    x,
                    y,
                    frame.width as i32,
                    frame.height as i32,
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
                )
            }
            .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn defer_resize_surfaces(
    host: HWND,
    overlay: HWND,
    host_x: i32,
    host_y: i32,
    host_frame: PixelSize,
    overlay_client: PixelSize,
    video_windows: &[HWND],
) -> Result<(), String> {
    let mut client_origin = POINT { x: 0, y: 0 };
    // SAFETY: the live host client origin is a valid in/out POINT.
    if !unsafe { ClientToScreen(host, &mut client_origin) }.as_bool() {
        return Err("Could not locate the native video client origin".into());
    }
    let host_frame_width = host_frame.width as i32;
    let host_frame_height = host_frame.height as i32;
    let WindowRects {
        outer: overlay_outer,
        client: overlay_inner,
    } = rectangles(overlay)?;
    let overlay_width = overlay_client.width.saturating_add(
        size(overlay_outer)
            .width
            .saturating_sub(size(overlay_inner).width),
    );
    let overlay_height = overlay_client.height.saturating_add(
        size(overlay_outer)
            .height
            .saturating_sub(size(overlay_inner).height),
    );
    // Win32 requires one parent per DeferWindowPos batch. The two top-level
    // surfaces are siblings; mpv's child surfaces belong in a separate batch.
    // SAFETY: the count reserves entries for the live top-level windows below.
    let batch = unsafe { BeginDeferWindowPos(2) }.map_err(|error| error.to_string())?;
    // SAFETY: the live batch receives the retained host HWND on its UI thread.
    let batch = unsafe {
        DeferWindowPos(
            batch,
            host,
            None,
            host_x,
            host_y,
            host_frame_width,
            host_frame_height,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
        )
    }
    .map_err(|error| error.to_string())?;
    let overlay_x =
        host_x.saturating_add(client_origin.x.saturating_sub(rectangles(host)?.outer.left));
    let overlay_y =
        host_y.saturating_add(client_origin.y.saturating_sub(rectangles(host)?.outer.top));
    // SAFETY: the previous deferred operation returned this batch, and the
    // retained overlay has the same native parent as the host.
    let batch = unsafe {
        DeferWindowPos(
            batch,
            overlay,
            None,
            overlay_x,
            overlay_y,
            i32::try_from(overlay_width).unwrap_or(i32::MAX),
            i32::try_from(overlay_height).unwrap_or(i32::MAX),
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
        )
    }
    .map_err(|error| error.to_string())?;
    // SAFETY: this consumes the live batch returned by the final deferred operation.
    unsafe { EndDeferWindowPos(batch) }.map_err(|error| error.to_string())?;
    if video_windows.is_empty() {
        return Ok(());
    }
    let count = i32::try_from(video_windows.len()).map_err(|error| error.to_string())?;
    // SAFETY: the checked count reserves entries for this host's child windows.
    let mut batch = unsafe { BeginDeferWindowPos(count) }.map_err(|error| error.to_string())?;
    for &video in video_windows {
        // SAFETY: video is the mpv child of this host. Its window thread pumps
        // Win32 messages. Apply its bounds immediately after the top-level
        // batch, before returning to the compositor/event loop.
        batch = unsafe {
            DeferWindowPos(
                batch,
                video,
                None,
                0,
                0,
                i32::try_from(overlay_client.width).unwrap_or(i32::MAX),
                i32::try_from(overlay_client.height).unwrap_or(i32::MAX),
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
            )
        }
        .map_err(|error| error.to_string())?
    }
    // SAFETY: the final deferred operation returned this live child-window batch.
    unsafe { EndDeferWindowPos(batch) }.map_err(|error| error.to_string())
}

struct MpvChildSearch {
    parent: HWND,
    matches: Vec<HWND>,
}

unsafe extern "system" fn find_mpv_child(hwnd: HWND, parameter: LPARAM) -> BOOL {
    // SAFETY: EnumChildWindows invokes this callback synchronously with the
    // live stack context supplied by mpv_child_window.
    let search = unsafe { &mut *(parameter.0 as *mut MpvChildSearch) };
    // SAFETY: the enumerator supplies the current child HWND by value.
    if unsafe { GetParent(hwnd) }.is_ok_and(|parent| parent == search.parent) {
        let mut title = [0_u16; 128];
        // SAFETY: the child is enumerated by Windows and the title buffer is writable.
        let length = unsafe { GetWindowTextW(hwnd, &mut title) }.max(0) as usize;
        let title = String::from_utf16_lossy(&title[..length.min(title.len())]);
        let title = title.to_ascii_lowercase();
        if title == "mpv" || title.ends_with(" - mpv") || title.ends_with(" — mpv") {
            search.matches.push(hwnd);
        }
    }
    BOOL(1)
}

fn mpv_child_windows(parent: HWND) -> Vec<HWND> {
    let mut search = MpvChildSearch {
        parent,
        matches: Vec::new(),
    };
    // The callback records matching children and always continues enumeration.
    // SAFETY: the callback receives a valid stack context for the duration of
    // this synchronous enumeration and only selects direct mpv-owned children.
    unsafe {
        let _ = EnumChildWindows(
            Some(parent),
            Some(find_mpv_child),
            LPARAM((&mut search as *mut MpvChildSearch) as isize),
        );
    }
    search.matches
}

fn visible_mpv_child_windows(parent: HWND) -> Vec<HWND> {
    // mpv can retain a hidden child while rebuilding its swap chain. Do not
    // resize that stale HWND on every alignment tick; it is aligned when shown.
    mpv_child_windows(parent)
        .into_iter()
        .filter(|window| {
            // SAFETY: this query accepts the HWND value even during a child-window handoff.
            unsafe { IsWindowVisible(*window) }.as_bool()
        })
        .collect()
}

/// Check the real embedded output surface before releasing a transition cover.
/// The owner can keep a steady client size while mpv is still resizing or
/// temporarily hiding its child window during a playlist item handoff.
pub(crate) fn native_video_surface_signature(window: &Window) -> Option<u64> {
    let Ok(handle) = window.window_handle() else {
        return None;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return None;
    };
    let host = HWND(handle.hwnd.get() as *mut _);
    let mut host_client = RECT::default();
    // SAFETY: the live Winit window owns this HWND and the output RECT is writable.
    if unsafe { GetClientRect(host, &mut host_client) }.is_err() {
        return None;
    }
    let expected = size(host_client);
    let mut surfaces = Vec::new();
    for video in visible_mpv_child_windows(host) {
        let Ok(WindowRects { client, .. }) = rectangles(video) else {
            return None;
        };
        let client_size = size(client);
        // A stale visible child must not make a newly-created surface appear
        // ready just because both happen to share one matching dimension.
        if client_size != expected {
            return None;
        }
        let mut title = [0_u16; 128];
        // SAFETY: video is a live, visible direct mpv child and title is writable.
        let length = unsafe { GetWindowTextW(video, &mut title) }.max(0) as usize;
        surfaces.push((
            video.0 as usize,
            client_size.width,
            client_size.height,
            title[..length.min(title.len())].to_vec(),
        ));
    }
    if surfaces.is_empty() {
        return None;
    }
    surfaces.sort_by_key(|(hwnd, _, _, _)| *hwnd);
    let mut signature = std::collections::hash_map::DefaultHasher::new();
    expected.width.hash(&mut signature);
    expected.height.hash(&mut signature);
    surfaces.hash(&mut signature);
    Some(signature.finish())
}

/// Keep the transparent controls over the native video client in one window
/// manager operation. Separate Slint size and position calls expose an
/// intermediate overlay frame while playlist items change aspect ratio.
#[derive(Clone, Copy)]
pub(crate) enum VideoLayout {
    FullClient,
    Artwork { bottom_inset: u32, visible: bool },
}

fn video_region(client: PixelSize, layout: VideoLayout) -> (POINT, PixelSize) {
    match layout {
        VideoLayout::FullClient => (POINT::default(), client),
        VideoLayout::Artwork {
            bottom_inset,
            visible,
        } if visible && client.height > bottom_inset => (
            POINT::default(),
            PixelSize {
                width: client.width,
                height: client.height - bottom_inset,
            },
        ),
        // Keep the decoder-owned child alive and visible to mpv, but wholly
        // outside its parent's clipping rectangle while artwork is hidden.
        VideoLayout::Artwork { .. } => (
            POINT { x: -2, y: -2 },
            PixelSize {
                width: 1,
                height: 1,
            },
        ),
    }
}

pub(crate) fn align_surfaces(
    host: &Window,
    overlay: &Window,
    layout: VideoLayout,
) -> Result<(), String> {
    let fullscreen = host.fullscreen().is_some();
    let host_handle = host.window_handle().map_err(|error| error.to_string())?;
    let RawWindowHandle::Win32(host_handle) = host_handle.as_raw() else {
        return Err("Video surface alignment requires a Windows host".into());
    };
    let host = HWND(host_handle.hwnd.get() as *mut _);
    // Winit's geometry can be stale or DPI-virtualized while the owner and
    // transparent overlay are settling after a monitor move or media resize.
    // Win32 client coordinates are the source of truth for the embedded video.
    let mut host_client = RECT::default();
    // SAFETY: host is the live native video HWND and host_client is writable.
    unsafe { GetClientRect(host, &mut host_client) }.map_err(|error| error.to_string())?;
    let mut position = POINT {
        x: host_client.left,
        y: host_client.top,
    };
    // SAFETY: ClientToScreen converts the live host's client origin in place.
    if !unsafe { ClientToScreen(host, &mut position) }.as_bool() {
        return Err("Could not locate the native video client origin".into());
    }
    let client_size = size(host_client);
    let (video_offset, video_size) = video_region(client_size, layout);
    let video_position = POINT {
        x: position.x.saturating_add(video_offset.x),
        y: position.y.saturating_add(video_offset.y),
    };
    let overlay_client_size = controls_client_size(client_size, fullscreen);
    let handle = overlay.window_handle().map_err(|error| error.to_string())?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err("Overlay alignment requires a Windows surface".into());
    };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    let WindowRects { outer, client } = rectangles(hwnd)?;
    let frame_width = size(outer).width.saturating_sub(size(client).width);
    let frame_height = size(outer).height.saturating_sub(size(client).height);
    let width = overlay_client_size.width.saturating_add(frame_width);
    let height = overlay_client_size.height.saturating_add(frame_height);
    let video_windows = visible_mpv_child_windows(host);
    let video_is_aligned = video_windows
        .iter()
        .all(|video| video_surface_is_aligned(*video, video_position, video_size));
    if outer.left == position.x
        && outer.top == position.y
        && size(outer).width == width
        && size(outer).height == height
        && video_is_aligned
    {
        return Ok(());
    }
    // Moving the owned Slint popup through a deferred batch can report success
    // while leaving its old screen origin intact. Position this single overlay
    // directly so WM_WINDOWPOSCHANGED reaches its Winit surface immediately.
    // SAFETY: hwnd is the live controls popup; all geometry comes from the
    // native host's client rectangle and its measured popup frame.
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            position.x,
            position.y,
            i32::try_from(width).unwrap_or(i32::MAX),
            i32::try_from(height).unwrap_or(i32::MAX),
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
        )
    }
    .map_err(|error| error.to_string())?;
    if !video_windows.is_empty() {
        // SAFETY: the count reserves entries for the retained host's direct children.
        let mut batch =
            unsafe { BeginDeferWindowPos(i32::try_from(video_windows.len()).unwrap_or(i32::MAX)) }
                .map_err(|error| error.to_string())?;
        for video in video_windows {
            // SAFETY: the previous operation returned this live batch and the HWND
            // comes from enumeration of this same host's direct children.
            batch = unsafe {
                DeferWindowPos(
                    batch,
                    video,
                    None,
                    video_offset.x,
                    video_offset.y,
                    i32::try_from(video_size.width).unwrap_or(i32::MAX),
                    i32::try_from(video_size.height).unwrap_or(i32::MAX),
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
                )
            }
            .map_err(|error| error.to_string())?;
        }
        // SAFETY: every child HWND was collected from the live host above.
        unsafe { EndDeferWindowPos(batch) }.map_err(|error| error.to_string())?;
    }

    // DeferWindowPos can succeed while Windows is still reconciling an owned
    // popup after a cross-monitor move. Report incomplete alignment so the
    // caller can retry from the host's native client geometry on the next tick.
    let WindowRects {
        outer: actual_outer,
        client: actual_client,
    } = rectangles(hwnd)?;
    if actual_outer.left != position.x
        || actual_outer.top != position.y
        || size(actual_outer).width != width
        || size(actual_outer).height != height
        || size(actual_client) != overlay_client_size
    {
        return Err("Native video controls did not reach the host client bounds".into());
    }
    if visible_mpv_child_windows(host)
        .iter()
        .any(|video| !video_surface_is_aligned(*video, video_position, video_size))
    {
        return Err("Native video child did not reach the host client bounds".into());
    }
    Ok(())
}

fn video_surface_is_aligned(
    video: HWND,
    host_client_origin: POINT,
    expected_size: PixelSize,
) -> bool {
    rectangles(video).is_ok_and(|WindowRects { outer, client }| {
        outer.left == host_client_origin.x
            && outer.top == host_client_origin.y
            && size(client) == expected_size
    })
}

fn controls_client_size(video: PixelSize, fullscreen: bool) -> PixelSize {
    // A monitor-sized WGL popup can bypass alpha composition on Windows drivers.
    // Leave its bottom scanline to native video; the host and mpv still fill the
    // monitor. Windowed mode restores exact client bounds. Physical evidence:
    // docs/adr/0003-native-presentation-boundary.md.
    PixelSize {
        width: video.width,
        height: if fullscreen {
            video.height.saturating_sub(1).max(1)
        } else {
            video.height
        },
    }
}

/// A window's outer frame in screen coordinates and its client area.
struct WindowRects {
    outer: RECT,
    client: RECT,
}

fn rectangles(hwnd: HWND) -> Result<WindowRects, String> {
    let mut outer = RECT::default();
    let mut client = RECT::default();
    // SAFETY: both output rectangles are writable and hwnd belongs to this window.
    unsafe {
        GetWindowRect(hwnd, &mut outer).map_err(|error| error.to_string())?;
        GetClientRect(hwnd, &mut client).map_err(|error| error.to_string())?;
    }
    Ok(WindowRects { outer, client })
}

fn size(rect: RECT) -> PixelSize {
    PixelSize {
        width: rect.right.saturating_sub(rect.left).max(0) as u32,
        height: rect.bottom.saturating_sub(rect.top).max(0) as u32,
    }
}

/// The outer frame and client size a resize asks Windows for.
#[derive(Debug, PartialEq, Eq)]
struct FrameTarget {
    frame: PixelSize,
    client: PixelSize,
}

fn target_dimensions(
    outer: PixelSize,
    client: PixelSize,
    target: PixelSize,
    area: ScreenRect,
    margin: u32,
) -> FrameTarget {
    let frame_width = outer.width.saturating_sub(client.width);
    let frame_height = outer.height.saturating_sub(client.height);
    let frame = PixelSize {
        width: target
            .width
            .saturating_add(frame_width)
            .min(area.size.width.saturating_sub(margin.saturating_mul(2))),
        height: target
            .height
            .saturating_add(frame_height)
            .min(area.size.height.saturating_sub(margin.saturating_mul(2))),
    };
    // Both native surfaces must follow the constrained frame in the same resize.
    let client = PixelSize {
        width: frame.width.saturating_sub(frame_width),
        height: frame.height.saturating_sub(frame_height),
    };
    FrameTarget { frame, client }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WS_CHILD, WS_POPUP,
        },
        core::w,
    };

    struct GeometryTestWindow(HWND);
    impl Drop for GeometryTestWindow {
        fn drop(&mut self) {
            // SAFETY: each hidden window is owned and destroyed on this test thread.
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }
    fn geometry_test_window(style: WINDOW_STYLE, parent: Option<HWND>) -> GeometryTestWindow {
        // SAFETY: STATIC is a system class; hidden windows never activate or
        // expose test surfaces. Parent handles outlive their children.
        GeometryTestWindow(unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("Riina geometry regression"),
                style,
                -30000,
                -30000,
                200,
                150,
                parent,
                None,
                None,
                None,
            )
            .unwrap()
        })
    }

    #[test]
    fn native_resize_separates_owned_top_levels_from_the_mpv_child_parent() {
        let host = geometry_test_window(WS_POPUP, None);
        let overlay = geometry_test_window(WS_POPUP, Some(host.0));
        let child = geometry_test_window(WS_CHILD, Some(host.0));
        let client = PixelSize {
            width: 400,
            height: 260,
        };
        let frame = PixelSize {
            width: 420,
            height: 300,
        };
        defer_resize_surfaces(host.0, overlay.0, -30000, -30000, frame, client, &[child.0])
            .unwrap();
        assert_eq!(size(rectangles(host.0).unwrap().outer), frame);
        assert_eq!(size(rectangles(overlay.0).unwrap().client), client);
        assert_eq!(size(rectangles(child.0).unwrap().client), client);
        // SAFETY: the test retains both windows on their owning thread for the queries.
        unsafe {
            assert!(!IsWindowVisible(host.0).as_bool());
            assert!(!IsWindowVisible(overlay.0).as_bool());
        }
    }

    #[test]
    fn fullscreen_controls_avoid_monitor_sized_gl_surface_and_restore_windowed_bounds() {
        let video = PixelSize {
            width: 3840,
            height: 2160,
        };
        assert_eq!(
            controls_client_size(video, true),
            PixelSize {
                width: 3840,
                height: 2159
            }
        );
        assert_eq!(controls_client_size(video, false), video);
    }

    #[test]
    fn fullscreen_controls_keep_a_valid_minimum_height() {
        assert_eq!(
            controls_client_size(
                PixelSize {
                    width: 1,
                    height: 1
                },
                true
            ),
            PixelSize {
                width: 1,
                height: 1
            },
        );
    }

    #[test]
    fn measured_wrapped_menu_height_is_reserved_without_growing_the_client() {
        let outer = PixelSize {
            width: 891,
            height: 1695,
        };
        let client = PixelSize {
            width: 855,
            height: 1477,
        };
        let target = PixelSize {
            width: 855,
            height: 1520,
        };
        let area = ScreenRect {
            x: 0,
            y: 0,
            size: PixelSize {
                width: 3840,
                height: 2016,
            },
        };
        assert_eq!(
            target_dimensions(outer, client, target, area, 72),
            FrameTarget {
                frame: PixelSize {
                    width: 891,
                    height: 1738,
                },
                client: target
            },
        );
    }

    #[test]
    fn native_frame_cannot_extend_past_the_work_area_inset() {
        let area = ScreenRect {
            x: -3840,
            y: 0,
            size: PixelSize {
                width: 3840,
                height: 2016,
            },
        };
        assert_eq!(
            target_dimensions(
                PixelSize {
                    width: 891,
                    height: 1738
                },
                PixelSize {
                    width: 855,
                    height: 1520
                },
                PixelSize {
                    width: 4000,
                    height: 2000
                },
                area,
                72,
            ),
            FrameTarget {
                frame: PixelSize {
                    width: 3696,
                    height: 1872,
                },
                client: PixelSize {
                    width: 3660,
                    height: 1654,
                }
            },
        );
    }
}
