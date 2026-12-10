//! The Linux probe for the start-up smoke run. Video shares the player's
//! OpenGL surface, so the player window is the only native surface to check.
//! Minimizing and restoring need an X11 window manager: Wayland offers no
//! client request to restore a minimized window.
use crate::PlayerWindow;
use crate::platform::PlatformError;
use crate::platform::gui_smoke::{Probe, SmokeRun, failed};
use slint::{ComponentHandle, Model, winit_030::WinitWindowAccessor};

pub(in crate::platform) fn start(app: &PlayerWindow) -> Option<SmokeRun> {
    crate::platform::gui_smoke::start(app, SharedProbe(app.as_weak()))
}

struct SharedProbe(slint::Weak<PlayerWindow>);

/// The player's client size and, where the display server reports it, its
/// position on the screen.
#[derive(Debug, PartialEq)]
struct Surfaces {
    size: [u32; 2],
    position: Option<[i32; 2]>,
}

impl Probe for SharedProbe {
    type Surfaces = Surfaces;

    fn is_live(&self) -> bool {
        self.0.upgrade().is_some()
    }

    fn surfaces(&self, app: &PlayerWindow) -> Result<Surfaces, PlatformError> {
        let window = app.window();
        if !window.is_visible() || window.is_minimized() {
            return Err(failed("The player window is hidden"));
        }
        let size = window.size();
        if size.width == 0 || size.height == 0 {
            return Err(failed("The player window has no client area"));
        }
        let position = window
            .with_winit_window(|window| window.inner_position().ok())
            .flatten()
            .map(|position| [position.x, position.y]);
        Ok(Surfaces {
            size: [size.width, size.height],
            position,
        })
    }

    fn check_fullscreen(&self, surfaces: &Surfaces) -> Result<(), PlatformError> {
        let app = self.player()?;
        // Wayland compositors need not report the output to the client.
        let monitor = app
            .window()
            .with_winit_window(|window| window.current_monitor().map(|monitor| monitor.size()))
            .flatten();
        if let Some(monitor) = monitor
            && surfaces.size != [monitor.width, monitor.height]
        {
            return Err(failed(format_args!(
                "Fullscreen player is {}x{} on a {}x{} display",
                surfaces.size[0], surfaces.size[1], monitor.width, monitor.height
            )));
        }
        Ok(())
    }

    fn check_playing_menus(&self) -> Result<(), PlatformError> {
        // The player's own menu lists these rows in its Audio menu.
        if self
            .player()?
            .playback_audio()
            .get_audio_tracks()
            .row_count()
            == 0
        {
            return Err(failed("The Audio menu lists no tracks during playback"));
        }
        Ok(())
    }

    fn set_owner_minimized(&self, minimized: bool) {
        if let Some(app) = self.0.upgrade() {
            app.window()
                .with_winit_window(|window| window.set_minimized(minimized));
        }
    }

    fn owner_minimized(&self) -> bool {
        self.0
            .upgrade()
            .is_some_and(|app| app.window().is_minimized())
    }
}

impl SharedProbe {
    fn player(&self) -> Result<PlayerWindow, PlatformError> {
        self.0
            .upgrade()
            .ok_or_else(|| failed("The player window has closed"))
    }
}
