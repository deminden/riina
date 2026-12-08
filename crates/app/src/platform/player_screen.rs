//! Use a previous player origin to choose a display, independent of window size.
use crate::PlayerWindow;
#[cfg(not(windows))]
use riina_core::{window_aspect::PixelSize, window_resize::ScreenRect};
use serde::{Deserialize, Serialize};
use slint::winit_030::WinitWindowAccessor;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Origin {
    x: i32,
    y: i32,
}

fn path() -> std::io::Result<PathBuf> {
    super::preferences_path().map(|path| path.with_file_name("player-display.json"))
}

fn read(path: &std::path::Path) -> Option<Origin> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
}

pub(super) fn saved_origin() -> Option<riina_core::window_resize::ScreenPoint> {
    read(&path().ok()?).map(|origin| riina_core::window_resize::ScreenPoint {
        x: origin.x,
        y: origin.y,
    })
}

pub(crate) fn remember(app: &PlayerWindow, window: &slint::Window) {
    if !window.is_visible()
        || app.get_fullscreen()
        || app.get_picture_in_picture_active()
        || app.music_mode_state().get_music_mode()
    {
        return;
    }
    let origin = window
        .with_winit_window(|native| {
            if native.is_visible() == Some(false)
                || !super::window_sizing::is_restored(native)
                || native.fullscreen().is_some()
            {
                return None;
            }
            let origin = native.outer_position().ok()?;
            Some(Origin {
                x: origin.x,
                y: origin.y,
            })
        })
        .flatten();
    if let Some(origin) = origin
        && let Err(error) = save(origin)
    {
        crate::diagnostics::warn!("Could not remember the player display: {error}");
    }
}

fn save(origin: Origin) -> std::io::Result<()> {
    let path = path()?;
    if read(&path) != Some(origin) {
        let json = serde_json::to_string(&origin).map_err(std::io::Error::other)?;
        super::save_preferences(&path, &json)?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub(super) fn prefer_saved_display(window: &(impl slint::ComponentHandle + 'static)) {
    let Some(origin) = saved_origin() else { return };
    let window = window.as_weak();
    // Fails only after the event loop has closed, when no window is left to update.
    let _ = slint::spawn_local(async move {
        let Some(window) = window.upgrade() else {
            return;
        };
        let view = window.window();
        let Ok(native) = view.winit_window().await else {
            return;
        };
        // Wayland has no global placement. Stay with the compositor's choice.
        if !view.is_visible() || native.outer_position().is_err() || native.fullscreen().is_some() {
            return;
        }
        let selected = native.available_monitors().find(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            contains(
                ScreenRect {
                    x: position.x,
                    y: position.y,
                    size: PixelSize {
                        width: size.width,
                        height: size.height,
                    },
                },
                origin,
            )
        });
        if let Some(monitor) = selected
            && native.current_monitor().as_ref() != Some(&monitor)
        {
            let position = monitor.position();
            let size = monitor.size();
            let frame = native.outer_size();
            let x = i64::from(position.x) + i64::from(size.width.saturating_sub(frame.width) / 2);
            let y = i64::from(position.y) + i64::from(size.height.saturating_sub(frame.height) / 2);
            if let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) {
                view.set_position(slint::PhysicalPosition::new(x, y));
            }
        }
    });
}

#[cfg(any(not(windows), test))]
fn contains(
    screen: riina_core::window_resize::ScreenRect,
    point: riina_core::window_resize::ScreenPoint,
) -> bool {
    let riina_core::window_resize::ScreenPoint { x, y } = point;
    let left = i64::from(screen.x);
    let top = i64::from(screen.y);
    (left..left + i64::from(screen.size.width)).contains(&i64::from(x))
        && (top..top + i64::from(screen.size.height)).contains(&i64::from(y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_core::{window_aspect::PixelSize, window_resize::ScreenRect};

    #[test]
    fn a_saved_origin_selects_the_containing_display_only() {
        let external = ScreenRect {
            x: -2560,
            y: -240,
            size: PixelSize {
                width: 2560,
                height: 1440,
            },
        };
        let primary = ScreenRect {
            x: 0,
            y: 0,
            size: PixelSize {
                width: 1920,
                height: 1080,
            },
        };
        assert!(contains(
            external,
            riina_core::window_resize::ScreenPoint { x: -1000, y: -40 }
        ));
        assert!(!contains(
            primary,
            riina_core::window_resize::ScreenPoint { x: -1000, y: -40 }
        ));
        assert!(!contains(
            external,
            riina_core::window_resize::ScreenPoint { x: 0, y: 40 }
        ));
        assert!(contains(
            primary,
            riina_core::window_resize::ScreenPoint { x: 0, y: 40 }
        ));
        assert!(![external, primary].into_iter().any(|screen| contains(
            screen,
            riina_core::window_resize::ScreenPoint { x: 9000, y: 7000 }
        )));
    }
}
