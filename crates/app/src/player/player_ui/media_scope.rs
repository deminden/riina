//! Identify the media that owns an interaction across the UI and engine.
use crate::PlayerWindow;
use riina_core::Playback;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct MediaScope {
    pub(super) generation: u64,
    open_request: i32,
}

impl MediaScope {
    pub(super) fn current(app: &PlayerWindow, playback: &Playback) -> Self {
        Self {
            generation: playback.generation,
            open_request: app.get_media_request_generation(),
        }
    }

    pub(super) fn matches(self, app: &PlayerWindow, playback: &Playback) -> bool {
        self == Self::current(app, playback)
    }

    pub(super) fn request_is_current(self, app: &PlayerWindow) -> bool {
        // The UI can request replacement before the engine advances its generation.
        self.open_request == app.get_media_request_generation()
    }
}
