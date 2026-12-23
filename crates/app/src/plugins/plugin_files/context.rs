//! Owned player snapshot and event diffs exposed to plugin APIs.
use riina_core::Phase;
use riina_ui::PlayerWindowMode;
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::Arc,
};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PlayerEvent {
    pub(crate) name: String,
    pub(crate) value: Option<Arc<serde_json::Value>>,
    pub(crate) media_generation: u64,
}

impl PlayerEvent {
    fn new(
        name: impl Into<String>,
        value: Option<Arc<serde_json::Value>>,
        media_generation: u64,
    ) -> Self {
        Self {
            name: name.into(),
            value,
            media_generation,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WindowProperties {
    pub(crate) values: BTreeMap<String, serde_json::Value>,
    pub(crate) current_screen: Option<String>,
}

impl From<BTreeMap<String, serde_json::Value>> for WindowProperties {
    fn from(values: BTreeMap<String, serde_json::Value>) -> Self {
        Self {
            values,
            current_screen: None,
        }
    }
}

impl Default for WindowProperties {
    fn default() -> Self {
        Self::from(BTreeMap::from([
            ("loaded".into(), serde_json::Value::Bool(false)),
            ("frame".into(), serde_json::Value::Null),
            ("ontop".into(), serde_json::Value::Null),
            ("visible".into(), serde_json::Value::Null),
            ("main".into(), serde_json::json!(false)),
            ("sidebar".into(), serde_json::Value::Null),
            ("screens".into(), serde_json::Value::Null),
            ("miniaturized".into(), serde_json::Value::Null),
        ]))
    }
}

impl WindowProperties {
    pub(crate) fn loaded(&self) -> bool {
        self.values
            .get("loaded")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WindowModes {
    fullscreen: Option<bool>,
    pip: Option<bool>,
    music_mode: bool,
}

impl WindowModes {
    pub(crate) fn property(self, name: &str) -> Option<serde_json::Value> {
        match name {
            "fullscreen" => Some(serde_json::json!(self.fullscreen)),
            "pip" => Some(serde_json::json!(self.pip)),
            "music-mode" => Some(serde_json::json!(self.music_mode)),
            _ => None,
        }
    }

    fn confirm(&mut self, mode: PlayerWindowMode, active: bool) -> Option<&'static str> {
        let (previous, event) = match mode {
            PlayerWindowMode::Fullscreen => (
                self.fullscreen.replace(active).unwrap_or_default(),
                "iina.window-fs.changed",
            ),
            PlayerWindowMode::PictureInPicture => (
                self.pip.replace(active).unwrap_or_default(),
                "iina.pip.changed",
            ),
            PlayerWindowMode::MusicMode => (
                std::mem::replace(&mut self.music_mode, active),
                "iina.music-mode.changed",
            ),
        };
        (previous != active).then_some(event)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PluginPlaylist {
    pub(crate) active: bool,
    pub(crate) entries: riina_core::playlist::PlaylistSnapshot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PluginPlayerFileContext {
    media_generation: u64,
    phase: Phase,
    pub(super) current_directory: Option<PathBuf>,
    pub(super) external_tracks: BTreeMap<String, PathBuf>,
    pub(super) core_properties: BTreeMap<String, serde_json::Value>,
    mpv_events: Arc<VecDeque<riina_core::MpvEventRecord>>,
    pub(super) chapters: Vec<serde_json::Value>,
    pub(super) playlist: PluginPlaylist,
    pub(super) core_version: serde_json::Value,
    pub(super) core_window_properties: WindowProperties,
    pub(super) window_modes: WindowModes,
    pub(super) recent_documents: Arc<Vec<serde_json::Value>>,
    pub(super) playback_history: Arc<Vec<serde_json::Value>>,
}

impl Default for PluginPlayerFileContext {
    fn default() -> Self {
        Self::new(None, BTreeMap::new())
    }
}

impl PluginPlayerFileContext {
    pub(crate) fn new(
        current_directory: Option<PathBuf>,
        external_tracks: BTreeMap<String, PathBuf>,
    ) -> Self {
        Self {
            media_generation: 0,
            phase: Phase::Stopped,
            current_directory,
            external_tracks,
            core_properties: BTreeMap::new(),
            mpv_events: Arc::default(),
            chapters: Vec::new(),
            playlist: PluginPlaylist::default(),
            core_version: serde_json::Value::Null,
            core_window_properties: WindowProperties::default(),
            window_modes: WindowModes {
                fullscreen: None,
                pip: None,
                music_mode: false,
            },
            recent_documents: Arc::default(),
            playback_history: Arc::default(),
        }
    }

    pub(crate) fn with_media_generation(mut self, generation: u64) -> Self {
        self.media_generation = generation;
        self
    }

    pub(super) fn media_generation(&self) -> u64 {
        self.media_generation
    }

    pub(crate) fn with_media_phase(mut self, phase: Phase) -> Self {
        self.phase = phase;
        self
    }

    fn media_ready(&self) -> bool {
        matches!(
            self.phase,
            Phase::Playing | Phase::Paused | Phase::Buffering | Phase::Seeking | Phase::Ended
        )
    }

    pub(crate) fn media_playing(&self) -> bool {
        self.phase == Phase::Playing
            || (matches!(self.phase, Phase::Buffering | Phase::Seeking)
                && self
                    .core_properties
                    .get("paused")
                    .and_then(serde_json::Value::as_bool)
                    == Some(false))
    }

    pub(crate) fn with_playlist(mut self, playback: &riina_core::Playback) -> Self {
        self.playlist = PluginPlaylist {
            active: matches!(
                playback.phase,
                Phase::Loading
                    | Phase::Playing
                    | Phase::Paused
                    | Phase::Buffering
                    | Phase::Seeking
                    | Phase::Ended
            ),
            entries: playback.playlist.clone(),
        };
        self
    }

    pub(crate) fn replace_playback_snapshot(&mut self, mut playback: Self) {
        // Window observations arrive independently of playback and media changes.
        playback.core_window_properties = std::mem::take(&mut self.core_window_properties);
        playback.window_modes = self.window_modes;
        *self = playback;
    }

    pub(crate) fn player_events_to(&self, next: &Self) -> Vec<PlayerEvent> {
        let mut events = Vec::new();
        let current = |name, value| PlayerEvent::new(name, value, next.media_generation);
        if !self.mpv_initialized() && next.mpv_initialized() {
            events.push(current("iina.mpv-initialized", None));
        }
        if self.media_generation != next.media_generation {
            events.push(current("iina.file-started", None));
        }
        if next.media_ready()
            && (self.media_generation != next.media_generation || !self.media_ready())
        {
            let url = next
                .core_properties
                .get("url")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            events.push(current(
                "iina.file-loaded",
                Some(serde_json::json!(url).into()),
            ));
        }
        let last_event_sequence = self.mpv_events.back().map_or(0, |event| event.sequence);
        for event in next
            .mpv_events
            .iter()
            .filter(|event| event.sequence > last_event_sequence)
        {
            events.push(PlayerEvent::new(
                format!("mpv.{}", event.name),
                event.value.clone(),
                event.media_generation,
            ));
        }
        events
    }

    pub(crate) fn window_events_to(&self, next: &WindowProperties) -> Vec<PlayerEvent> {
        let mut events = Vec::new();
        let event = |name, value| PlayerEvent::new(name, value, self.media_generation);
        let previous = &self.core_window_properties.values;
        let screen_changed = self
            .core_window_properties
            .current_screen
            .as_ref()
            .zip(next.current_screen.as_ref())
            .is_some_and(|(old, new)| old != new);
        let next = &next.values;
        let previous_frame = previous.get("frame");
        let next_frame = next.get("frame");
        if let (Some(previous), Some(current)) = (previous_frame, next_frame)
            && previous.is_object()
            && current.is_object()
        {
            let changed = |key| previous.get(key) != current.get(key);
            if ["x", "y"].into_iter().any(changed) {
                events.push(event("iina.window-moved", Some(current.clone().into())));
            }
            if ["width", "height"].into_iter().any(changed) {
                events.push(event("iina.window-resized", Some(current.clone().into())));
            }
        }
        if let (Some(previous), Some(current)) = (
            previous.get("window-size-adjusted-event"),
            next.get("window-size-adjusted-event"),
        ) && previous != current
            && let Some(frame) = next.get("frame").filter(|frame| frame.is_object())
        {
            events.push(event(
                "iina.window-size-adjusted",
                Some(frame.clone().into()),
            ));
        }
        if let (Some(previous), Some(current)) = (
            previous.get("main").and_then(serde_json::Value::as_bool),
            next.get("main").and_then(serde_json::Value::as_bool),
        ) && previous != current
        {
            events.push(event(
                "iina.window-main.changed",
                Some(serde_json::json!(current).into()),
            ));
        }
        if let (Some(previous), Some(current)) = (
            previous
                .get("miniaturized")
                .and_then(serde_json::Value::as_bool),
            next.get("miniaturized")
                .and_then(serde_json::Value::as_bool),
        ) && previous != current
        {
            events.push(event(
                if current {
                    "iina.window-miniaturized"
                } else {
                    "iina.window-deminiaturized"
                },
                None,
            ));
        }
        if screen_changed {
            events.push(event("iina.window-screen.changed", None));
        }
        events
    }

    pub(crate) fn with_mpv_events(
        mut self,
        events: Arc<VecDeque<riina_core::MpvEventRecord>>,
    ) -> Self {
        self.mpv_events = events;
        self
    }

    pub(crate) fn with_core_snapshot(
        mut self,
        properties: BTreeMap<String, serde_json::Value>,
        chapters: Vec<serde_json::Value>,
    ) -> Self {
        self.core_properties = properties;
        self.chapters = chapters;
        self
    }

    pub(crate) fn with_recent_documents(
        mut self,
        recent_documents: Arc<Vec<serde_json::Value>>,
    ) -> Self {
        self.recent_documents = recent_documents;
        self
    }

    pub(crate) fn with_playback_history(
        mut self,
        playback_history: Arc<Vec<serde_json::Value>>,
    ) -> Self {
        self.playback_history = playback_history;
        self
    }

    pub(crate) fn with_core_version(mut self, version: serde_json::Value) -> Self {
        self.core_version = version;
        self
    }

    pub(crate) fn mpv_initialized(&self) -> bool {
        self.core_version
            .get("mpv")
            .and_then(serde_json::Value::as_str)
            .is_some()
    }

    pub(crate) fn set_core_window_properties(&mut self, mut properties: WindowProperties) {
        if properties.loaded() {
            self.window_modes.fullscreen.get_or_insert(false);
            self.window_modes.pip.get_or_insert(false);
            if properties.current_screen.is_none() {
                properties.current_screen = self.core_window_properties.current_screen.take();
            }
        }
        self.core_window_properties = properties;
    }

    pub(crate) fn confirm_window_mode(
        &mut self,
        mode: PlayerWindowMode,
        active: bool,
    ) -> Option<(&'static str, WindowModes)> {
        self.window_modes
            .confirm(mode, active)
            .map(|event| (event, self.window_modes))
    }
}

#[cfg(test)]
mod mpv_event_bridge_tests {
    use super::*;

    #[test]
    fn player_context_delivers_each_native_mpv_event_once_across_coalesced_updates() {
        let initial = PluginPlayerFileContext::default();
        let mut state = riina_core::Playback::default();
        state.record_mpv_property("pause".into(), serde_json::json!(true), 4);
        state.begin_load();
        state.record_mpv_event("start-file".into());
        state.record_mpv_event("property-change".into());
        state.record_mpv_property("pause".into(), serde_json::json!(false), 5);
        state.record_mpv_event("file-loaded".into());
        let playback = PluginPlayerFileContext::default()
            .with_media_generation(state.generation)
            .with_mpv_events(state.mpv_events);

        assert_eq!(
            initial.player_events_to(&playback),
            vec![
                PlayerEvent::new("iina.file-started", None, 1),
                PlayerEvent::new("mpv.pause.changed", Some(serde_json::json!(true).into()), 0),
                PlayerEvent::new("mpv.start-file", None, 1),
                PlayerEvent::new("mpv.property-change", None, 1),
                PlayerEvent::new(
                    "mpv.pause.changed",
                    Some(serde_json::json!(false).into()),
                    1
                ),
                PlayerEvent::new("mpv.file-loaded", None, 1),
            ]
        );
        assert!(playback.player_events_to(&playback).is_empty());
    }
}
