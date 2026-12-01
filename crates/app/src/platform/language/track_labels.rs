use riina_core::{Track, TrackKind};

/// Owned captions can be used by native menus, playback feedback and the engine worker.
#[derive(Clone)]
pub(crate) struct TrackLabels {
    untitled: String,
    default_track: String,
    pub(crate) none: String,
    audio: String,
    video: String,
    subtitle: String,
    pub(crate) secondary_subtitle: String,
    pub(crate) subtitle_menu: String,
    pub(crate) no_subtitles_loaded: String,
    pub(crate) no_external_subtitles: String,
}

impl TrackLabels {
    pub(crate) fn from_ui(text: riina_ui::TrackText<'_>) -> Self {
        Self {
            untitled: text.get_untitled().into(),
            default_track: text.get_default_track().into(),
            none: text.get_none().into(),
            audio: text.get_audio().into(),
            video: text.get_video().into(),
            subtitle: text.get_subtitle().into(),
            secondary_subtitle: text.get_secondary_subtitle().into(),
            subtitle_menu: text.get_subtitle_menu().into(),
            no_subtitles_loaded: text.get_no_subtitles_loaded().into(),
            no_external_subtitles: text.get_no_external_subtitles().into(),
        }
    }

    pub(crate) fn title(&self, track: &Track) -> String {
        track.display_name_with_labels(&self.untitled, &self.default_track)
    }

    pub(crate) fn kind(&self, kind: TrackKind) -> &str {
        match kind {
            TrackKind::Audio => &self.audio,
            TrackKind::Video => &self.video,
            TrackKind::Sub => &self.subtitle,
        }
    }
}

impl Default for TrackLabels {
    fn default() -> Self {
        Self {
            untitled: "No Title".into(),
            default_track: "Default".into(),
            none: "<None>".into(),
            audio: "Audio".into(),
            video: "Video".into(),
            subtitle: "Subtitle".into(),
            secondary_subtitle: "Second Subtitle".into(),
            subtitle_menu: "Subtitles menu".into(),
            no_subtitles_loaded: "No subtitles loaded".into(),
            no_external_subtitles: "No external subtitles found".into(),
        }
    }
}
