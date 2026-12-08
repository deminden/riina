//! Remember the History window's normal bounds and table widths per profile.
use super::super::auxiliary_frame::{self, Frame, positive};
use crate::{PlaybackHistoryWindow, PlayerWindow};
use serde::{Deserialize, Serialize};
use slint::ComponentHandle;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    frame: Option<Frame>,
    progress_width: Option<f32>,
    played_at_width: Option<f32>,
}

pub(super) struct Layout {
    path: PathBuf,
    saved: Saved,
    last_normal_frame: Option<Frame>,
}

impl Layout {
    pub(super) fn load(preferences: &Path) -> Self {
        let path = preferences.with_file_name("playback-history-layout.json");
        let saved: Saved = std::fs::read_to_string(&path)
            .ok()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        Self {
            path,
            saved,
            last_normal_frame: saved.frame,
        }
    }

    pub(super) fn restore_columns(&self, window: &PlaybackHistoryWindow) {
        if let Some(width) = self.saved.progress_width.filter(|width| positive(*width)) {
            window.set_progress_column_width(width);
        }
        if let Some(width) = self.saved.played_at_width.filter(|width| positive(*width)) {
            window.set_played_at_column_width(width);
        }
    }

    pub(super) fn place(&self, window: &PlaybackHistoryWindow, owner: Option<&PlayerWindow>) {
        auxiliary_frame::place(window, self.saved.frame, owner);
    }

    pub(super) fn sample(&mut self, window: &slint::Window) {
        if let Some(frame) = Frame::capture(window) {
            self.last_normal_frame = Some(frame);
        }
    }

    pub(super) fn save(&mut self, window: &PlaybackHistoryWindow) -> std::io::Result<()> {
        self.sample(window.window());
        let current = Saved {
            frame: self.last_normal_frame,
            progress_width: Some(window.get_progress_column_width())
                .filter(|width| positive(*width)),
            played_at_width: Some(window.get_played_at_column_width())
                .filter(|width| positive(*width)),
        };
        if self.saved != current {
            let json = serde_json::to_string(&current).map_err(std::io::Error::other)?;
            crate::platform::save_preferences(&self.path, &json)?;
            self.saved = current;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use i_slint_backend_testing::ElementHandle;
    use slint::{
        LogicalPosition, LogicalSize,
        platform::{Key, PointerEventButton, WindowEvent},
    };

    #[test]
    fn history_columns_resize_by_pointer_keyboard_and_accessibility_and_reopen_with_saved_widths()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let profile = riina_test_support::TempDir::new("history-layout")?;
        let preferences = profile.path().join("preferences.json");
        let window = PlaybackHistoryWindow::new()?;
        window.window().set_size(LogicalSize::new(800.0, 600.0));
        window.show()?;
        let progress = ElementHandle::find_by_accessible_label(&window, "Progress column width")
            .next()
            .unwrap();
        let position = progress.absolute_position();
        let start = LogicalPosition::new(position.x + 5.0, position.y + 12.0);
        let left = LogicalPosition::new(start.x - 30.0, start.y);
        let view = window.window();
        view.dispatch_event(WindowEvent::PointerPressed {
            position: start,
            button: PointerEventButton::Left,
        });
        view.dispatch_event(WindowEvent::PointerMoved { position: left });
        view.dispatch_event(WindowEvent::PointerReleased {
            position: left,
            button: PointerEventButton::Left,
        });
        assert_eq!(window.get_progress_column_width(), 175.0);
        view.dispatch_event(WindowEvent::KeyPressed {
            text: Key::LeftArrow.into(),
        });
        assert_eq!(window.get_progress_column_width(), 183.0);

        let time = ElementHandle::find_by_accessible_label(&window, "Played At column width")
            .next()
            .unwrap();
        time.set_accessible_value("240");
        assert_eq!(window.get_played_at_column_width(), 240.0);
        view.set_size(LogicalSize::new(400.0, 200.0));
        window.set_group_mode(1);
        assert!(progress.accessible_value_maximum().unwrap() < 183.0);
        for label in [
            "Date",
            "Folder & Website",
            "Clear History",
            "History search options",
            "Search playback history",
            "Played At column width",
        ] {
            let item = ElementHandle::find_by_accessible_label(&window, label)
                .next()
                .unwrap();
            let position = item.absolute_position();
            let size = item.size();
            assert!(size.width > 0.0 && size.height > 0.0, "{label}");
            assert!(
                position.x >= 0.0 && position.x + size.width <= 400.0,
                "{label}"
            );
            assert!(
                position.y >= 0.0 && position.y + size.height <= 200.0,
                "{label}"
            );
        }
        assert_eq!(window.get_progress_column_width(), 183.0);

        Layout::load(&preferences).save(&window)?;
        window.hide()?;
        let reopened = PlaybackHistoryWindow::new()?;
        Layout::load(&preferences).restore_columns(&reopened);
        assert_eq!(reopened.get_progress_column_width(), 183.0);
        assert_eq!(reopened.get_played_at_column_width(), 240.0);
        Ok(())
    }
}
