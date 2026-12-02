//! Observe Music Mode resizing and display heights on Linux.
use crate::{
    PlayerWindow, music_mode_layout,
    platform::{active_poll::ActivePoll, window_sizing::compact_content_height_limit},
};
use riina_core::window_aspect::PixelSize;
use riina_ui::PlayerMusicModeState;
use slint::ComponentHandle;
use std::time::Duration;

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
                && music_mode_layout::can_resize(&app)
                && !window.is_maximized()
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

pub(in crate::platform) fn observe(
    app: &PlayerWindow,
    window: &slint::Window,
    requested: PixelSize,
    timer: &slint::Timer,
) {
    // The desktop can repeat the windowed size after a fullscreen exit.
    // Compare with the compact target even if the last event had the same size.
    let resizing_catalog = music_mode_layout::can_resize(app) && !window.is_maximized() && {
        let settled = music_mode_layout::compact_window_target(app, window);
        (requested.width, requested.height) != (settled.width, settled.height)
    };
    if !resizing_catalog {
        timer.stop();
        app.global::<PlayerMusicModeState>()
            .set_music_mode_live_catalog_height(-1.0);
        return;
    }
    music_mode_layout::preview_resize(app, requested.height, f64::from(window.scale_factor()));
    let weak = app.as_weak();
    timer.start(
        slint::TimerMode::SingleShot,
        Duration::from_millis(200),
        move || {
            if let Some(app) = weak.upgrade() {
                app.invoke_music_mode_resize_finished();
            }
        },
    );
}
