//! Store Inspector dimensions separately from the watched-property list.
use super::super::auxiliary_frame::{Frame, positive};
use crate::PlayerWindow;
use riina_ui::MediaInspectorWindow;
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    frame: Option<Frame>,
    name_width: Option<f32>,
}

pub(super) struct Layout {
    path: PathBuf,
    saved: Saved,
    last_normal_frame: Option<Frame>,
}

impl Layout {
    pub(super) fn load(preferences: &Path, window: &MediaInspectorWindow) -> Self {
        let path = preferences.with_file_name("inspector-layout.json");
        let saved = std::fs::read_to_string(&path)
            .ok()
            .and_then(|json| serde_json::from_str::<Saved>(&json).ok())
            .unwrap_or_default();
        if let Some(width) = saved.name_width.filter(|width| positive(*width)) {
            window.set_name_column_width(width);
        }
        Self {
            path,
            saved,
            last_normal_frame: saved.frame,
        }
    }

    pub(super) fn place(&self, window: &MediaInspectorWindow, player: &PlayerWindow) {
        let frame = self.saved.frame;
        let window = window.as_weak();
        let player = player.as_weak();
        let _ = slint::spawn_local(async move {
            let Some(window) = window.upgrade() else {
                return;
            };
            let Ok(native) = window.window().winit_window().await else {
                return;
            };
            if window.window().is_visible()
                && !frame.is_some_and(|frame| frame.restore(window.window(), &native))
                && let Some(player) = player.upgrade()
            {
                crate::platform::center_auxiliary_window(&window, &player);
            }
        });
    }

    pub(super) fn sample(&mut self, window: &MediaInspectorWindow) {
        if let Some(frame) = Frame::capture(window.window()) {
            self.last_normal_frame = Some(frame);
        }
    }

    pub(super) fn save(&mut self, window: &MediaInspectorWindow) -> std::io::Result<()> {
        self.sample(window);
        let current = Saved {
            frame: self.last_normal_frame,
            name_width: Some(window.get_name_column_width()).filter(|width| positive(*width)),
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
    use riina_ui::{InspectorField, InspectorTab};
    use slint::{
        LogicalPosition, LogicalSize, VecModel,
        platform::{Key, PointerEventButton, WindowEvent},
    };
    use std::rc::Rc;

    #[test]
    fn inspector_watch_layout_resizes_and_preserves_the_requested_column()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let profile = riina_test_support::TempDir::new("inspector-layout")?;
        let preferences = profile.path().join("preferences.json");
        let window = MediaInspectorWindow::new()?;
        let native = window.window();
        native.set_size(LogicalSize::new(750.0, 481.0));
        window.set_selected_tab(InspectorTab::Status);
        let rows = (0..32)
            .map(|index| InspectorField {
                label: format!("property-{index}").into(),
                ..InspectorField::default()
            })
            .collect::<Vec<_>>();
        window.set_watches(Rc::new(VecModel::from(rows)).into());
        window.show()?;

        let divider = ElementHandle::find_by_accessible_label(&window, "Name column width")
            .next()
            .unwrap();
        let list = ElementHandle::find_by_accessible_label(&window, "Watched Properties")
            .find(|item| item.size().height > 40.0)
            .unwrap();
        let height = list.size().height;
        let position = divider.absolute_position();
        let start = LogicalPosition::new(position.x + 5.0, position.y + 10.0);
        let end = LogicalPosition::new(start.x + 40.0, start.y);
        native.dispatch_event(WindowEvent::PointerPressed {
            position: start,
            button: PointerEventButton::Left,
        });
        native.dispatch_event(WindowEvent::PointerMoved { position: end });
        native.dispatch_event(WindowEvent::PointerReleased {
            position: end,
            button: PointerEventButton::Left,
        });
        assert_eq!(window.get_name_column_width(), 220.0);
        native.dispatch_event(WindowEvent::KeyPressed {
            text: Key::RightArrow.into(),
        });
        assert_eq!(window.get_name_column_width(), 228.0);

        divider.set_accessible_value("540");
        assert_eq!(window.get_name_column_width(), 540.0);
        native.set_size(LogicalSize::new(456.0, 700.0));
        assert!(list.size().height > height + 150.0);
        assert!(divider.accessible_value_maximum().unwrap() < 540.0);
        assert_eq!(window.get_name_column_width(), 540.0);

        Layout::load(&preferences, &window).save(&window)?;
        window.hide()?;
        let reopened = MediaInspectorWindow::new()?;
        Layout::load(&preferences, &reopened);
        assert_eq!(reopened.get_name_column_width(), 540.0);
        Ok(())
    }
}
