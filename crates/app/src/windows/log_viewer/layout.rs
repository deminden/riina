//! Keep the Log Viewer's last normal frame in its profile.
use super::super::auxiliary_frame::{self, Frame};
use crate::{LogViewerWindow, PlayerWindow};
use slint::{
    ComponentHandle,
    winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent},
};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

pub(super) struct Layout {
    path: PathBuf,
    saved: Option<Frame>,
    last_normal: Option<Frame>,
}

impl Layout {
    pub(super) fn load(preferences: &Path) -> Self {
        let path = preferences.with_file_name("log-viewer-frame.json");
        let saved = std::fs::read_to_string(&path)
            .ok()
            .and_then(|json| serde_json::from_str::<Frame>(&json).ok())
            .filter(|frame| frame.valid_size());
        Self {
            path,
            saved,
            last_normal: saved,
        }
    }

    pub(super) fn observe(layout: &Rc<RefCell<Self>>, window: &LogViewerWindow) {
        let layout = layout.clone();
        window.window().on_winit_window_event(move |window, event| {
            if matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_))
                && window.is_visible()
            {
                layout.borrow_mut().record(Frame::capture(window));
            }
            EventResult::Propagate
        });
    }

    pub(super) fn place(&self, window: &LogViewerWindow, owner: Option<&PlayerWindow>) {
        auxiliary_frame::place(window, self.saved, owner);
    }

    pub(super) fn save(&mut self, window: &slint::Window) -> std::io::Result<()> {
        self.record(Frame::capture(window));
        self.persist()
    }

    fn record(&mut self, frame: Option<Frame>) {
        if let Some(frame) = frame {
            self.last_normal = Some(frame);
        }
    }

    fn persist(&mut self) -> std::io::Result<()> {
        if let Some(frame) = self.last_normal.filter(|frame| Some(*frame) != self.saved) {
            let json = serde_json::to_string(&frame).map_err(std::io::Error::other)?;
            crate::platform::save_preferences(&self.path, &json)?;
            self.saved = Some(frame);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_normal_frame_replaces_bad_data_and_survives_a_non_normal_close()
    -> Result<(), Box<dyn std::error::Error>> {
        let profile = riina_test_support::TempDir::new("log-viewer-frame")?;
        let preferences = profile.path().join("preferences.json");
        let mut layout = Layout::load(&preferences);
        std::fs::write(&layout.path, r#"{"logical_width":0,"logical_height":500}"#)?;
        layout = Layout::load(&preferences);
        assert!(layout.saved.is_none());
        let frame = serde_json::from_str::<Frame>(
            r#"{"logical_width":980.0,"logical_height":620.0,"outer_position":[-1430,70]}"#,
        )?;
        layout.record(Some(frame));
        layout.record(None);
        layout.persist()?;
        assert_eq!(Layout::load(&preferences).saved, Some(frame));
        assert!(!preferences.exists());
        Ok(())
    }
}
