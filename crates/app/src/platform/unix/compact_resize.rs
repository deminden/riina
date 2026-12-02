//! Observe Music Mode resizing and display heights on Linux.
use super::visibility::is_wayland_window;
use crate::{
    PlayerWindow, music_mode_layout,
    platform::{active_poll::ActivePoll, window_sizing::compact_content_height_limit},
    window_aspect::defer_window_update,
};
use riina_core::window_aspect::PixelSize;
use riina_ui::PlayerMusicModeState;
use slint::ComponentHandle;
use std::{cell::Cell, rc::Rc, time::Duration};

#[derive(Default)]
pub(crate) struct DisplayHeightWatch(ActivePoll);

impl DisplayHeightWatch {
    pub(crate) fn update(&self, app: &PlayerWindow) {
        let mode = app.global::<PlayerMusicModeState>();
        if !(mode.get_music_mode_show_album_art() || mode.get_music_mode_show_playlist()) {
            self.stop();
            return;
        }

        // Moving between Wayland outputs at the same scale can leave the
        // window without a move, scale change or configure event.
        const INTERVAL: Duration = Duration::from_millis(250);
        let mut last_height = compact_content_height_limit(app.window());
        let weak = app.as_weak();
        self.0.start_if_idle(INTERVAL, move || {
            let app = weak.upgrade()?;
            let window = app.window();
            if window.is_visible()
                && can_resize(&app, window)
                && let Some(height) = compact_content_height_limit(window)
                && last_height.replace(height) != Some(height)
            {
                app.invoke_music_mode_changed();
            }
            Some(INTERVAL)
        });
    }

    pub(crate) fn stop(&self) {
        self.0.stop();
    }
}

#[derive(Default)]
pub(in crate::platform) struct ResizeObservation {
    settle: slint::Timer,
    scale_update_pending: Rc<Cell<bool>>,
}

impl ResizeObservation {
    pub(in crate::platform) fn scale_changed(&self, app: &PlayerWindow, window: &slint::Window) {
        if !is_wayland_window(window) || !can_resize(app, window) {
            return;
        }
        // Wayland emits a resize with the new scale before returning to the
        // event loop. Keep it out of the manual catalog resize path.
        self.cancel_preview(app);
        defer_window_update(app, &self.scale_update_pending, |app| {
            if can_resize(&app, app.window()) {
                app.invoke_music_mode_changed();
            }
        });
    }

    pub(in crate::platform) fn observe(
        &self,
        app: &PlayerWindow,
        window: &slint::Window,
        requested: PixelSize,
    ) {
        if self.scale_update_pending.get() {
            return;
        }

        // The desktop can repeat the windowed size after a fullscreen exit.
        // Compare with the compact target even if the last event had the same size.
        let resizing_catalog = can_resize(app, window) && {
            let settled = music_mode_layout::compact_window_target(app, window);
            (requested.width, requested.height) != (settled.width, settled.height)
        };
        if !resizing_catalog {
            self.cancel_preview(app);
            return;
        }
        music_mode_layout::preview_resize(app, requested.height, f64::from(window.scale_factor()));
        let weak = app.as_weak();
        self.settle.start(
            slint::TimerMode::SingleShot,
            Duration::from_millis(200),
            move || {
                if let Some(app) = weak.upgrade() {
                    app.invoke_music_mode_resize_finished();
                }
            },
        );
    }

    fn cancel_preview(&self, app: &PlayerWindow) {
        self.settle.stop();
        app.global::<PlayerMusicModeState>()
            .set_music_mode_live_catalog_height(-1.0);
    }
}

fn can_resize(app: &PlayerWindow, window: &slint::Window) -> bool {
    music_mode_layout::can_resize(app) && !window.is_maximized()
}
