//! The Windows probe for the start-up smoke run: native window bounds, the
//! window menu and the owner window that hosts mpv's video.
use crate::platform::PlatformError;
use crate::platform::gui_smoke::{Probe, failed};
use crate::{NativeVideoHost, PlayerWindow};
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{ComponentHandle, Model, winit_030::WinitWindowAccessor};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::ClientToScreen,
    UI::WindowsAndMessaging::{
        GetClientRect, GetMenu, GetMenuItemCount, GetMenuState, GetMenuStringW, GetSubMenu,
        IsWindowVisible, MF_BYPOSITION, MF_DISABLED, MF_GRAYED,
    },
};

pub(super) use crate::platform::gui_smoke::SmokeRun;

pub(super) fn start(app: &PlayerWindow, host: &NativeVideoHost) -> Option<SmokeRun> {
    crate::platform::gui_smoke::start(app, NativeProbe(host.as_weak()))
}

struct NativeProbe(slint::Weak<NativeVideoHost>);

impl NativeProbe {
    fn host(&self) -> Result<NativeVideoHost, PlatformError> {
        self.0
            .upgrade()
            .ok_or_else(|| failed("The native video host has closed"))
    }
}

impl Probe for NativeProbe {
    type Surfaces = Surfaces;

    fn is_live(&self) -> bool {
        self.0.upgrade().is_some()
    }

    fn surfaces(&self, app: &PlayerWindow) -> Result<Surfaces, PlatformError> {
        surfaces(app, &self.host()?)
    }

    fn check_fullscreen(&self, snapshot: &Surfaces) -> Result<(), PlatformError> {
        if snapshot.menu != 0
            || snapshot.controls[2] != snapshot.video[2]
            || snapshot.controls[3] + 1 != snapshot.video[3]
        {
            return Err(failed(
                "Fullscreen overlay does not preserve the alpha workaround",
            ));
        }
        Ok(())
    }

    fn check_playing_menus(&self) -> Result<(), PlatformError> {
        check_audio_menu(&self.host()?)
    }

    fn set_owner_minimized(&self, minimized: bool) {
        if let Some(host) = self.0.upgrade() {
            host.window()
                .with_winit_window(|window| window.set_minimized(minimized));
        }
    }

    fn owner_minimized(&self) -> bool {
        self.0
            .upgrade()
            .is_some_and(|host| host.window().is_minimized())
    }
}

#[derive(Debug, PartialEq)]
struct Surfaces {
    video: [i32; 4],
    controls: [i32; 4],
    menu: isize,
}
fn hwnd(window: &slint::Window) -> Result<HWND, PlatformError> {
    window
        .with_winit_window(|w| {
            w.window_handle().ok().and_then(|h| match h.as_raw() {
                RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
                _ => None,
            })
        })
        .flatten()
        .ok_or_else(|| failed("No realized native smoke window"))
}
fn bounds(hwnd: HWND) -> Result<[i32; 4], PlatformError> {
    let mut rect = RECT::default();
    let mut point = POINT::default();
    // SAFETY: handles belong to retained live test windows; outputs are writable.
    unsafe {
        GetClientRect(hwnd, &mut rect).map_err(failed)?;
        if !ClientToScreen(hwnd, &mut point).as_bool() || !IsWindowVisible(hwnd).as_bool() {
            return Err(failed("Native playback window is hidden"));
        }
    }
    Ok([
        point.x,
        point.y,
        rect.right - rect.left,
        rect.bottom - rect.top,
    ])
}
fn surfaces(app: &PlayerWindow, host: &NativeVideoHost) -> Result<Surfaces, PlatformError> {
    let host_hwnd = hwnd(host.window())?;
    let controls = hwnd(app.window())?;
    let signature = host
        .window()
        .with_winit_window(super::window_geometry::native_video_surface_signature)
        .flatten();
    if signature.is_none() {
        return Err(failed("No visible aligned mpv child"));
    }
    let video = bounds(host_hwnd)?;
    let controls = bounds(controls)?;
    if video[..2] != controls[..2] {
        return Err(failed("Controls detached from video"));
    }
    // SAFETY: host remains retained on this UI thread.
    let menu = unsafe { GetMenu(host_hwnd) }.0 as isize;
    Ok(Surfaces {
        video,
        controls,
        menu,
    })
}
fn check_audio_menu(host: &NativeVideoHost) -> Result<(), PlatformError> {
    let window = hwnd(host.window())?;
    let text = host.global::<riina_ui::PlaybackMenuText>();
    let section = text.get_audio_title();
    let tracks = text.get_audio_track_title();
    let external = text.get_load_external_audio_title();
    // SAFETY: menu handles are read from the retained realized host.
    unsafe {
        let menu = GetMenu(window);
        let mut found = false;
        for index in 0..GetMenuItemCount(Some(menu)) {
            let mut text = [0u16; 128];
            let n = GetMenuStringW(menu, index as u32, Some(&mut text), MF_BYPOSITION);
            if String::from_utf16_lossy(&text[..n.max(0) as usize]) != section.as_str() {
                continue;
            }
            let audio = GetSubMenu(menu, index);
            let mut items = 0;
            for item in 0..GetMenuItemCount(Some(audio)) {
                let n = GetMenuStringW(audio, item as u32, Some(&mut text), MF_BYPOSITION);
                let label = String::from_utf16_lossy(&text[..n.max(0) as usize]);
                if label == tracks.as_str() || label == external.as_str() {
                    if GetMenuState(audio, item as u32, MF_BYPOSITION)
                        & (MF_DISABLED.0 | MF_GRAYED.0)
                        != 0
                    {
                        return Err(failed(format_args!(
                            "Audio action remains disabled: {label}"
                        )));
                    }
                    if label == tracks.as_str()
                        && GetMenuItemCount(Some(GetSubMenu(audio, item))) < 1
                    {
                        return Err(failed("Audio tracks submenu is empty"));
                    }
                    items += 1;
                }
            }
            found = items == 2;
        }
        if !found || host.get_audio_track_menu_rows().row_count() == 0 {
            return Err(failed("Audio menu contract is missing"));
        }
    }
    Ok(())
}
