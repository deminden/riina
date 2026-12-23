//! A presentation owns its native target; the shared controller never handles HWNDs.
use super::{display_color, frame_capture::FrameCapture};
use crate::platform::PlatformError;
use crate::{NativeVideoHost, PlayerWindow};
use riina_core::{Playback, color_output::DisplayColor};
use riina_mpv::Player;
use slint::winit_030::winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{sync::Arc, time::Duration};
use windows::Win32::Foundation::HWND;

const SERVICE: &str = "presentation";

fn failed(cause: impl std::fmt::Display) -> PlatformError {
    PlatformError::failed(SERVICE, cause)
}

#[derive(Clone)]
pub(crate) struct NativePresentation {
    // UiSession drops the player before this retained target. Decoder callbacks
    // cannot outlive its HWND, even if another owner releases its window first.
    _window: Arc<Window>,
    hwnd: isize,
    wid: u32,
    host: slint::Weak<NativeVideoHost>,
    material_capture: Option<FrameCapture>,
}

impl NativePresentation {
    pub(super) fn new(
        window: Arc<Window>,
        host: slint::Weak<NativeVideoHost>,
    ) -> Result<Self, PlatformError> {
        let hwnd = match window.window_handle().map_err(failed)?.as_raw() {
            RawWindowHandle::Win32(handle) => handle.hwnd.get(),
            _ => return Err(failed("Native video requires a Windows HWND")),
        };
        let wid = u32::try_from(hwnd as usize).map_err(failed)?;
        let material_capture = match FrameCapture::new(HWND(hwnd as *mut _)) {
            Ok(capture) => Some(capture),
            Err(error) => {
                crate::diagnostics::warn!(
                    "Windows video capture unavailable; controls use a plain background: {error}"
                );
                None
            }
        };
        Ok(Self {
            _window: window,
            hwnd,
            wid,
            host,
            material_capture,
        })
    }

    pub(super) fn owner_handle(&self) -> isize {
        self.hwnd
    }

    pub(crate) fn webview_parent_window(&self) -> Arc<Window> {
        self._window.clone()
    }

    pub(crate) fn host(&self) -> slint::Weak<NativeVideoHost> {
        self.host.clone()
    }

    pub(crate) fn material_capture(&self) -> Option<FrameCapture> {
        self.material_capture.clone()
    }

    pub(crate) fn display_color(&self) -> DisplayColor {
        display_color::of_window(&self._window)
    }

    pub(crate) fn start_engine(
        &self,
        options: riina_mpv::StartupOptions,
        notify: impl Fn(Arc<Playback>) + Send + 'static,
    ) -> Result<Player, riina_mpv::EngineError> {
        Player::start_native_window(
            &super::services::playback_library(),
            self.wid,
            options,
            notify,
        )
    }
}

pub(super) fn watch_display_color(host: &NativeVideoHost, app: &PlayerWindow, timer: &Timer) {
    let host = host.as_weak();
    let app = app.as_weak();
    timer.start(TimerMode::Repeated, Duration::from_secs(2), move || {
        if let (Some(host), Some(app)) = (host.upgrade(), app.upgrade()) {
            crate::platform::update_display_color(
                &app,
                display_color::of_slint_window(host.window()),
            );
        }
    });
}
