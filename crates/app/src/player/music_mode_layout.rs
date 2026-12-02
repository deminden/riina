use crate::{PlayerWindow, platform::window_sizing, window_aspect};
use riina_core::window_aspect::PixelSize;
use riina_ui::PlayerMusicModeState;
use slint::{
    ComponentHandle, PhysicalSize, Window,
    winit_030::{WinitWindowAccessor, winit::dpi::LogicalSize},
};
use std::cell::Cell;

pub(crate) const WINDOW_WIDTH: f64 = 300.0;
pub(crate) const DEFAULT_CATALOG_HEIGHT: f32 = 300.0;
const MIN_CATALOG_HEIGHT: f64 = 200.0;

#[derive(Clone, Copy)]
pub(crate) struct MainWindowFrame {
    size: slint::PhysicalSize,
    position: slint::PhysicalPosition,
    maximized: bool,
}

impl MainWindowFrame {
    pub(crate) fn leave(window: &slint::Window) -> Self {
        let maximized = window.is_maximized();
        if maximized {
            window.set_maximized(false);
        }
        Self {
            size: client_size(window),
            position: window.position(),
            maximized,
        }
    }

    pub(crate) fn restore(self, window: &Window, overlay: Option<&Window>) {
        window.with_winit_window(|native| {
            native.set_min_inner_size(Some(LogicalSize::new(285.0, 120.0)));
        });
        let current = client_size(window);
        window_aspect::resize_centered(
            window,
            PixelSize {
                width: current.width,
                height: current.height,
            },
            PixelSize {
                width: self.size.width,
                height: self.size.height,
            },
            overlay,
        );
        self.restore_placement(window);
    }

    pub(crate) fn restore_placement(self, window: &slint::Window) {
        let origin_is_visible = window
            .with_winit_window(|native| {
                native.available_monitors().any(|monitor| {
                    let origin = monitor.position();
                    let size = monitor.size();
                    let x = i64::from(self.position.x) - i64::from(origin.x);
                    let y = i64::from(self.position.y) - i64::from(origin.y);
                    (0..i64::from(size.width)).contains(&x)
                        && (0..i64::from(size.height)).contains(&y)
                })
            })
            .unwrap_or(true);
        if origin_is_visible {
            window.set_position(self.position);
        }
        if self.maximized {
            window.set_maximized(true);
        }
    }
}

pub(crate) fn client_size(window: &slint::Window) -> slint::PhysicalSize {
    // The fullscreen exit can complete before Slint consumes its resize event.
    window
        .with_winit_window(|native| {
            let size = native.inner_size();
            slint::PhysicalSize::new(size.width, size.height)
        })
        .unwrap_or_else(|| window.size())
}

pub(crate) fn compact_window_target(app: &PlayerWindow, window: &Window) -> PhysicalSize {
    // Win32 constrains both native layers together after measuring the decorations.
    #[cfg(target_os = "windows")]
    let maximum = None;
    #[cfg(not(target_os = "windows"))]
    let maximum = window_sizing::compact_content_height_limit(window);
    compact_size(app, f64::from(window.scale_factor()), maximum)
}

fn compact_size(app: &PlayerWindow, scale: f64, maximum_height: Option<u32>) -> PhysicalSize {
    let desired = physical(base_height(app) + visible_catalog_height(app), scale);
    let controls = physical(
        f64::from(
            app.global::<PlayerMusicModeState>()
                .get_control_bar_height(),
        ),
        scale,
    );
    let height = desired.min(maximum_height.unwrap_or(desired).max(controls));
    PhysicalSize::new(physical(WINDOW_WIDTH, scale), height)
}

fn visible_catalog_height(app: &PlayerWindow) -> f64 {
    let mode = app.global::<PlayerMusicModeState>();
    if mode.get_music_mode_show_playlist() {
        f64::from(mode.get_music_mode_catalog_height())
    } else {
        0.0
    }
}

pub(crate) fn base_height(app: &PlayerWindow) -> f64 {
    let mode = app.global::<PlayerMusicModeState>();
    f64::from(mode.get_control_bar_height()) + f64::from(mode.get_artwork_height())
}

pub(crate) fn physical(points: f64, scale: f64) -> u32 {
    (points * scale).round() as u32
}

pub(crate) fn can_resize(app: &PlayerWindow) -> bool {
    app.get_loaded()
        && !app.get_fullscreen()
        && app.global::<PlayerMusicModeState>().get_music_mode()
}

pub(crate) fn preview_resize(app: &PlayerWindow, height: u32, scale: f64) {
    let additional = (f64::from(height) / scale - base_height(app)).max(0.0);
    app.global::<PlayerMusicModeState>()
        .set_music_mode_live_catalog_height(additional as f32);
}

fn settled_catalog_height(height: u32, base: f64, scale: f64) -> Option<f32> {
    // Compare the physical threshold directly so fractional display scales
    // cannot round a drag at the threshold to the hidden side.
    (height >= physical(base + MIN_CATALOG_HEIGHT, scale))
        .then(|| (f64::from(height) / scale - base) as f32)
}

pub(crate) fn finish_resize(app: &PlayerWindow, window: &Window) {
    let mode = app.global::<PlayerMusicModeState>();
    if mode.get_music_mode_live_catalog_height() < 0.0 {
        return;
    }
    mode.set_music_mode_live_catalog_height(-1.0);
    if !can_resize(app) || window.is_maximized() {
        return;
    }
    let scale = f64::from(window.scale_factor());
    let catalog = settled_catalog_height(client_size(window).height, base_height(app), scale);
    let shown = catalog.is_some();
    mode.set_music_mode_catalog_height(catalog.unwrap_or(DEFAULT_CATALOG_HEIGHT));
    mode.set_music_mode_show_playlist(shown);
    // The panel can keep its visibility while the window still needs a snap.
    app.invoke_music_mode_changed();
}

pub(crate) fn apply_compact_size(
    app: &PlayerWindow,
    window: &Window,
    overlay: Option<&Window>,
    previous_base_height: &Cell<Option<f64>>,
) {
    let scale = f64::from(window.scale_factor());
    let base = base_height(app);
    let target = compact_window_target(app, window);
    let minimum = base.min(f64::from(target.height) / scale);
    window.with_winit_window(|native| {
        native.set_min_inner_size(Some(LogicalSize::new(WINDOW_WIDTH, minimum)));
    });
    let mode = app.global::<PlayerMusicModeState>();
    if mode.get_music_mode_live_catalog_height() >= 0.0 {
        return;
    }
    let previous_base = previous_base_height.replace(Some(base));
    let catalog = visible_catalog_height(app);
    let offset_y =
        previous_base.map_or(0, |previous| artwork_offset(previous, base, catalog, scale));
    let current = client_size(window);
    let size = PixelSize {
        width: target.width,
        height: target.height,
    };
    if current == target && offset_y == 0 {
        #[cfg(target_os = "linux")]
        window_sizing::fit_compact_position(window, size);
        return;
    }
    if previous_base.is_none() {
        let before = PixelSize {
            width: current.width,
            height: current.height,
        };
        window_aspect::resize_centered(window, before, size, overlay);
    } else {
        window_sizing::resize_compact_content(window, size, offset_y, overlay);
    }
}

fn artwork_offset(previous_base: f64, base: f64, catalog: f64, scale: f64) -> i32 {
    // Keep the new catalog height in both terms. It only grows below the
    // controls, but it affects how each complete client rounds to pixels.
    let previous = i64::from(physical(previous_base + catalog, scale));
    let current = i64::from(physical(base + catalog, scale));
    (previous - current).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

pub(crate) fn artwork_height(aspect_ratio: f64) -> f64 {
    if aspect_ratio.is_finite() && aspect_ratio > 0.0 {
        (WINDOW_WIDTH / aspect_ratio).round().max(1.0)
    } else {
        WINDOW_WIDTH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artwork_and_catalog_use_the_same_sizes_as_the_compact_view()
    -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        let mode = app.global::<PlayerMusicModeState>();
        mode.set_music_mode(true);
        mode.set_music_mode_artwork_height(artwork_height(1.0) as f32);
        assert_eq!(compact_size(&app, 1.0, None), PhysicalSize::new(300, 390));
        mode.set_music_mode_show_playlist(true);
        assert_eq!(compact_size(&app, 1.0, None), PhysicalSize::new(300, 690));
        assert_eq!(
            compact_size(&app, 1.0, Some(500)),
            PhysicalSize::new(300, 500)
        );
        assert_eq!(
            compact_size(&app, 1.0, Some(72)),
            PhysicalSize::new(300, 90)
        );
        assert_eq!(mode.get_music_mode_catalog_height(), DEFAULT_CATALOG_HEIGHT);

        mode.set_music_mode_show_album_art(false);
        assert_eq!(
            compact_size(&app, 1.0, Some(500)),
            PhysicalSize::new(300, 372)
        );
        mode.set_music_mode_show_playlist(false);
        assert_eq!(compact_size(&app, 3.0, None), PhysicalSize::new(900, 216));
        Ok(())
    }

    #[test]
    fn portrait_and_wide_media_keep_their_displayed_ratio() {
        assert_eq!(artwork_height(0.5), 600.0);
        assert_eq!(artwork_height(2.0), 150.0);
    }

    #[test]
    fn unknown_dimensions_use_the_square_artwork_region() {
        assert_eq!(artwork_height(0.0), 300.0);
        assert_eq!(artwork_height(f64::NAN), 300.0);
    }

    #[test]
    fn artwork_changes_move_the_top_edge_by_the_base_delta() {
        for scale in [1.0, 1.25, 1.5, 3.0] {
            for catalog in [0.0, 200.5, 300.0] {
                let opened = artwork_offset(72.0, 259.0, catalog, scale);
                assert!(opened < 0);
                assert_eq!(opened, -artwork_offset(259.0, 72.0, catalog, scale));
                assert_eq!(artwork_offset(259.0, 259.0, catalog, scale), 0);
                let before = 600 + i64::from(physical(72.0 + catalog, scale));
                let after = 600 + i64::from(opened) + i64::from(physical(259.0 + catalog, scale));
                assert_eq!(before, after);
            }
        }
    }

    #[test]
    fn compact_drawer_uses_the_native_pixel_threshold_and_keeps_the_dragged_height() {
        for scale in [1.0, 1.25, 1.5, 3.0] {
            for base in [72.0, 259.0] {
                let threshold = physical(base + MIN_CATALOG_HEIGHT, scale);
                assert_eq!(settled_catalog_height(threshold - 1, base, scale), None);
                let opened = settled_catalog_height(threshold, base, scale).unwrap();
                assert_eq!(physical(base + f64::from(opened), scale), threshold);
                let dragged = threshold + 95;
                let opened = settled_catalog_height(dragged, base, scale).unwrap();
                assert_eq!(physical(base + f64::from(opened), scale), dragged);
            }
        }
    }
}
