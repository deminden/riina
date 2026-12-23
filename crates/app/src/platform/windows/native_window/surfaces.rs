//! Composition and verified alignment of the two native surfaces.
#[cfg(test)]
mod tests;
use super::super::window_geometry;
use crate::{NativeVideoHost, PlayerWindow, repeating_timer::RepeatingTimer};
use slint::{
    ComponentHandle,
    winit_030::{WinitWindowAccessor, winit},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
#[cfg(debug_assertions)]
use windows::Win32::{Foundation::RECT, UI::WindowsAndMessaging::GetWindowRect};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::{
        Dwm::{
            DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BB_TRANSITIONONMAXIMIZED, DWM_BLURBEHIND,
            DwmEnableBlurBehindWindow, DwmExtendFrameIntoClientArea,
        },
        Gdi::{CreateRectRgn, DeleteObject},
    },
    UI::{
        Controls::MARGINS,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, STYLESTRUCT, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SendMessageW,
            SetWindowLongPtrW, SetWindowPos, WINDOW_STYLE, WM_NCDESTROY, WM_STYLECHANGING,
            WS_CAPTION, WS_EX_LAYERED, WS_EX_TRANSPARENT, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
            WS_SYSMENU, WS_THICKFRAME,
        },
    },
};
use windows::core::BOOL;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

thread_local! {
    // Surface alignment retries run every frame. Report each new failure once
    // so a persistent native-window mismatch stays diagnosable without flooding logs.
    static LAST_OVERLAY_ALIGNMENT_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
    #[cfg(debug_assertions)]
    static ALIGNMENT_WINDOWS_REPORTED: Cell<bool> = const { Cell::new(false) };
}

pub(super) async fn align_realized_overlay(
    host: &NativeVideoHost,
    app: &PlayerWindow,
) -> Result<(), Box<dyn std::error::Error>> {
    // A queued adapter's geometry may be overwritten when its HWND is created.
    let window = app.window().winit_window().await?;
    enable_video_transparency(&window).map_err(std::io::Error::other)?;
    align(host.window(), app);
    Ok(())
}

/// The parts of a window that only the framed owner may have.
const OVERLAY_FRAME: WINDOW_STYLE = WINDOW_STYLE(
    WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0,
);

/// Winit writes its standard frame styles again whenever it shows, hides or
/// otherwise changes the popup. DWM then outlines the popup, rounds its corners
/// and paints caption buttons over the video, even in fullscreen.
fn refuse_frame(hwnd: HWND) -> Result<(), String> {
    // SAFETY: the callback keeps no reference data and removes itself with its live window.
    if unsafe { SetWindowSubclass(hwnd, Some(frameless_proc), FRAMELESS_SUBCLASS, 0) }.as_bool() {
        Ok(())
    } else {
        Err("Could not keep the native video overlay frameless".into())
    }
}

const FRAMELESS_SUBCLASS: usize = 1;

unsafe extern "system" fn frameless_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _refdata: usize,
) -> LRESULT {
    if message == WM_STYLECHANGING && wparam.0 as i32 == GWL_STYLE.0 {
        // SAFETY: Windows supplies a writable STYLESTRUCT for the length of this message.
        let styles = unsafe { &mut *(lparam.0 as *mut STYLESTRUCT) };
        styles.styleNew &= !OVERLAY_FRAME.0;
    } else if message == WM_NCDESTROY {
        // SAFETY: this is the last message for the window that owns the subclass.
        // A failed removal has no further effect.
        let _ = unsafe { RemoveWindowSubclass(hwnd, Some(frameless_proc), FRAMELESS_SUBCLASS) };
    }
    // SAFETY: every message continues through the original subclass chain.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

// Slint can change the popup's native styles while creating its shared menu.
// Preserve Winit's layered composition surface, but restore interactive hit
// testing after the shared menu has made the popup click-through.
pub(super) fn enable_video_transparency(window: &winit::window::Window) -> Result<(), String> {
    let handle = window.window_handle().map_err(|error| error.to_string())?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err("Native video transparency requires a Windows window".into());
    };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    refuse_frame(hwnd)?;
    // Winit may provide WS_EX_LAYERED for per-pixel alpha composition. Preserve
    // its style and remove only the click-through flag that blocks control input.
    // SAFETY: the borrowed controls HWND is live and GWL_EXSTYLE reads style bits by value.
    let extended_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    let interactive_style = extended_style & !(WS_EX_TRANSPARENT.0 as isize);
    // SAFETY: the borrowed controls HWND is live and GWL_STYLE reads style bits by value.
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) };
    // Slint's popup can retain caption flags despite its frameless attributes.
    // A fully extended DWM frame would paint a second set of caption buttons
    // over the video. Only the framed owner provides these window controls.
    let frameless_style = style & !(OVERLAY_FRAME.0 as isize);
    if interactive_style != extended_style || frameless_style != style {
        // SAFETY: hwnd is the retained, realized Slint chrome window. The style
        // change leaves its owner and taskbar attributes intact.
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, interactive_style);
            SetWindowLongPtrW(hwnd, GWL_STYLE, frameless_style);
            SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED
                    | SWP_NOMOVE
                    | SWP_NOSIZE
                    | SWP_NOACTIVATE
                    | SWP_NOOWNERZORDER
                    | SWP_NOZORDER,
            )
            .map_err(|error| format!("Could not enable native video control input: {error}"))?;
        }
    }
    // SAFETY: the controls window remains live while the applied style is checked.
    let effective_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    if effective_style & (WS_EX_TRANSPARENT.0 as isize) != 0 {
        return Err("The native video overlay is still mouse-transparent".into());
    }
    if (effective_style ^ extended_style) & (WS_EX_LAYERED.0 as isize) != 0 {
        return Err("The native video overlay lost its layered composition style".into());
    }
    // SAFETY: the controls window remains live while the applied frame bits are checked.
    if unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } & (OVERLAY_FRAME.0 as isize) != 0 {
        return Err("The native video overlay still has a non-client frame".into());
    }
    // An empty blur region enables pixel alpha without requesting an opaque
    // whole-window backdrop. A null region instead covers the entire client,
    // including the otherwise clear fullscreen area around the controller.
    // SAFETY: the empty rectangle is supplied by value and the caller owns any returned region.
    let region = unsafe { CreateRectRgn(0, 0, 0, 0) };
    if region.0.is_null() {
        return Err("Could not create the controls' transparent composition region".into());
    }
    let blur_behind = DWM_BLURBEHIND {
        dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION | DWM_BB_TRANSITIONONMAXIMIZED,
        fEnable: BOOL(1),
        hRgnBlur: region,
        fTransitionOnMaximized: BOOL(0),
    };
    // Windows 8+ no longer blurs with this legacy API, but Microsoft documents
    // that it still enables DWM to honor this window's per-pixel alpha values.
    // The actual Windows material comes from the sampled-video Acrylic layer.
    // SAFETY: the controls HWND, initialized settings and GDI region remain live for DWM.
    let result = unsafe { DwmEnableBlurBehindWindow(hwnd, &blur_behind) };
    // SAFETY: DWM copies the region and this call still owns the original GDI object.
    if !unsafe { DeleteObject(region.into()) }.as_bool() {
        crate::diagnostics::warn!("Could not release the video-overlay composition region");
    }
    result
        .map_err(|error| format!("Could not restore video-overlay alpha composition: {error}"))?;
    // Blur-behind alone leaves a DWM tint over the clear WGL client on Windows
    // 11, lifting blacks and dimming HDR highlights beneath the controls HWND.
    // Extend the frame through the entire client so zero-alpha pixels reveal
    // native video unchanged, including after Slint recreates this window.
    let margins = MARGINS {
        cxLeftWidth: -1,
        cxRightWidth: -1,
        cyTopHeight: -1,
        cyBottomHeight: -1,
    };
    // SAFETY: DWM synchronously reads these initialized margins for the live HWND.
    unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) }
        .map_err(|error| format!("Could not clear the video-overlay frame tint: {error}"))?;
    Ok(())
}

pub(super) fn dismiss_unaligned_transition_cover(app: &PlayerWindow) {
    if app.rendered_video().get_native_transition_frame() {
        // A retained frame is opaque by design. If the controls HWND cannot be
        // verified over its video host, discard it before it can remain painted
        // at the overlay's previous desktop coordinates.
        app.rendered_video().set_native_transition_frame(false);
        app.rendered_video()
            .set_video_frame(slint::Image::default());
        app.window().request_redraw();
    }
}

pub(super) fn set_overlay_visibility(app: &PlayerWindow, visible: bool) {
    app.window().with_winit_window(|overlay| {
        overlay.set_visible(visible);
        if visible {
            // A move/fullscreen transition may hide the popup while its
            // previous redraw is queued. Re-arm the native paint event so
            // the restored surface cannot retain that frame indefinitely.
            overlay.request_redraw();
        }
    });
}

pub(super) fn align(host: &slint::Window, chrome: &PlayerWindow) -> bool {
    let mut aligned = false;
    host.with_winit_window(|window| {
        chrome.window().with_winit_window(|overlay| {
            #[cfg(debug_assertions)]
            ALIGNMENT_WINDOWS_REPORTED.with(|reported| {
                if !reported.replace(true) {
                    let hwnd = |window: &winit::window::Window| {
                        window.window_handle().ok().and_then(|handle| match handle.as_raw() {
                            RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
                            _ => None,
                        })
                    };
                    let host_hwnd = hwnd(window);
                    let overlay_hwnd = hwnd(overlay);
                    let bounds = |hwnd: HWND| {
                        let mut rect = RECT::default();
                        // SAFETY: Each handle was read from its live Winit window.
                        unsafe { GetWindowRect(hwnd, &mut rect) }
                            .ok()
                            .map(|_| (rect.left, rect.top, rect.right, rect.bottom))
                    };
                    crate::diagnostics::warn!(
                        "Native video alignment HWNDs: host={host_hwnd:?} bounds={:?}; controls={overlay_hwnd:?} bounds={:?}",
                        host_hwnd.and_then(bounds),
                        overlay_hwnd.and_then(bounds),
                    );
                }
            });
            let layout = if chrome.music_mode_state().get_music_mode() {
                let music = chrome.music_mode_state();
                let scale = window.scale_factor();
                let client_height = f64::from(window.inner_size().height) / scale;
                let catalog = music.invoke_displayed_catalog_height(client_height as f32);
                let bottom_inset = f64::from(music.get_control_bar_height()) + f64::from(catalog);
                window_geometry::VideoLayout::Artwork {
                    bottom_inset: (bottom_inset * scale).round() as u32,
                    visible: music.get_music_mode_show_album_art(),
                }
            } else {
                window_geometry::VideoLayout::FullClient
            };
            if let Err(error) = window_geometry::align_surfaces(window, overlay, layout) {
                let error = error.to_string();
                dismiss_unaligned_transition_cover(chrome);
                // Winit can still report pre-move coordinates while Windows is
                // reconciling an owned popup. Writing those stale coordinates
                // back here can detach the black-backed transparent surface
                // from playback. Keep the Win32 client bounds authoritative;
                // the next alignment tick retries after the move settles.
                let should_report = LAST_OVERLAY_ALIGNMENT_ERROR.with(|previous| {
                    let mut previous = previous.borrow_mut();
                    if previous.as_deref() == Some(error.as_str()) {
                        false
                    } else {
                        *previous = Some(error.clone());
                        true
                    }
                });
                if should_report {
                    crate::diagnostics::warn!("Could not align native video controls atomically: {error}");
                }
            } else {
                aligned = true;
            }
        });
    });
    if !aligned {
        dismiss_unaligned_transition_cover(chrome);
    }
    if aligned {
        LAST_OVERLAY_ALIGNMENT_ERROR.with(|previous| *previous.borrow_mut() = None);
    }
    aligned
}

pub(super) fn sync_native_theme(
    host: &winit::window::Window,
    dark_theme: bool,
    last_native_theme: &Cell<Option<bool>>,
) {
    // Native-video playback uses separate HWNDs for the framed host and
    // transparent controls. Keep the Windows caption/menu and Mica tone in the
    // same appearance as the controls when the user's theme changes.
    if last_native_theme.get() == Some(dark_theme) {
        return;
    }
    let Ok(handle) = host.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    // Slint 1.18 does not expose WindowAdapter::set_color_scheme publicly, so
    // its Muda menubar misses app-driven theme changes. Muda 0.19.3's public
    // Menu::set_theme_for_hwnd sends this private update message; mirror that
    // call for the known live HWND and keep the crate version pinned above.
    const MUDA_MENU_UPDATE_THEME: u32 = 201;
    let menu_theme = if dark_theme {
        muda::MenuTheme::Dark
    } else {
        muda::MenuTheme::Light
    };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    // SAFETY: this HWND is the live Winit host whose Slint Muda menubar is
    // attached before this synchronization timer starts.
    unsafe {
        SendMessageW(
            hwnd,
            MUDA_MENU_UPDATE_THEME,
            None,
            Some(LPARAM(menu_theme as isize)),
        );
    }
    // Winit's `theme()` reports the cached system scheme, not the explicit
    // app-selected override. Apply only on transitions, after Muda's redraw
    // request so non-client activation cannot leave the caption in the old tone.
    host.set_theme(Some(if dark_theme {
        winit::window::Theme::Dark
    } else {
        winit::window::Theme::Light
    }));
    last_native_theme.set(Some(dark_theme));
}

const ALIGNMENT_RETRY: Duration = Duration::from_millis(16);
// mpv can still resize its child without telling the host, so a settled player
// keeps checking at a rate that costs little while nothing moves.
const ALIGNMENT_SETTLED: Duration = Duration::from_millis(100);
const TICKS_UNTIL_SETTLED: u32 = 60;

/// Follow a change closely, then slow down once the surfaces have stayed put.
#[derive(Default)]
struct AlignmentCadence(Cell<u32>);

impl AlignmentCadence {
    fn next(&self, steady: bool) -> Duration {
        let ticks = if steady {
            self.0.get().saturating_add(1)
        } else {
            0
        };
        self.0.set(ticks);
        if ticks < TICKS_UNTIL_SETTLED {
            ALIGNMENT_RETRY
        } else {
            ALIGNMENT_SETTLED
        }
    }
}

/// Retry at once after an event left the surfaces apart.
pub(super) fn retry_alignment(timer: &slint::Timer) {
    timer.set_interval(ALIGNMENT_RETRY);
}

pub(super) fn watch_alignment(
    host: &NativeVideoHost,
    chrome: &PlayerWindow,
    timer: &Rc<RepeatingTimer>,
    overlay_hidden: &Rc<Cell<bool>>,
) {
    let alignment_host = host.as_weak();
    let alignment_chrome = chrome.as_weak();
    let timer_overlay_hidden = overlay_hidden.clone();
    let last_native_theme = Rc::new(Cell::new(None));
    let alignment_native_theme = last_native_theme.clone();
    let cadence = AlignmentCadence::default();
    let alignment_timer = Rc::downgrade(timer);
    timer.start(slint::TimerMode::Repeated, ALIGNMENT_RETRY, move || {
        if let (Some(host), Some(chrome)) = (alignment_host.upgrade(), alignment_chrome.upgrade()) {
            host.window().with_winit_window(|window| {
                sync_native_theme(
                    window,
                    chrome.appearance().get_dark_theme(),
                    &alignment_native_theme,
                );
            });
            // mpv can resize or hide its child HWND during a
            // playlist handoff without resizing the host. Repair
            // that transient independently of host WM_SIZE events.
            let aligned = align(host.window(), &chrome);
            if aligned && timer_overlay_hidden.get() {
                set_overlay_visibility(&chrome, true);
                timer_overlay_hidden.set(false);
            } else if !aligned && !timer_overlay_hidden.get() {
                // The retry loop is also the fallback when Winit
                // misses a host move notification. Never leave a
                // detached transparent surface visible at its old
                // desktop coordinates while geometry catches up.
                set_overlay_visibility(&chrome, false);
                timer_overlay_hidden.set(true);
            }
            let steady = aligned && !chrome.rendered_video().get_native_transition_frame();
            let interval = cadence.next(steady);
            if let Some(timer) = alignment_timer.upgrade()
                && timer.interval() != interval
            {
                timer.set_interval(interval);
            }
        }
    });
}
