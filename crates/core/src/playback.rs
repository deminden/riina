//! Observed playback state; the backend remains the only playback clock.
use crate::{
    CapturedFrame, Chapter, EngineNotices, LoopMode, PlaylistEntry, Track, TrackKind,
    audio_preferences, crop, crop_geometry::DisplayRect, music_mode, playlist::PlaylistSnapshot,
    screenshot, subtitle_color, video_controls,
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
    time::Instant,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Stopped,
    Loading,
    Playing,
    Paused,
    Buffering,
    Seeking,
    Ended,
    Failed,
}

impl Phase {
    pub fn has_loaded_file(self) -> bool {
        matches!(
            self,
            Self::Playing | Self::Paused | Self::Buffering | Self::Seeking | Self::Ended
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FileFeedback {
    #[default]
    Idle,
    Loading,
    Restarted(Instant),
    StoppedByEngine,
    OpenCancelled {
        stream_attempt: u64,
    },
    OpenFailed {
        stream_attempt: Option<u64>,
    },
}

impl FileFeedback {
    pub fn suppresses_changes(self, now: Instant) -> bool {
        match self {
            Self::Idle
            | Self::StoppedByEngine
            | Self::OpenCancelled { .. }
            | Self::OpenFailed { .. } => false,
            Self::Loading => true,
            Self::Restarted(at) => {
                now.saturating_duration_since(at) < std::time::Duration::from_millis(200)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RememberedVolume {
    pub revision: u64,
    pub level: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistChange {
    Added(std::num::NonZeroUsize),
    Cleared,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaylistFeedback {
    pub sequence: u64,
    pub generation: u64,
    pub change: PlaylistChange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterFeedback {
    pub sequence: u64,
    pub index: usize,
    /// Empty for an untitled chapter.
    pub title: Arc<str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterChange {
    Added(Arc<str>),
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterFeedback {
    pub sequence: u64,
    pub change: FilterChange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackAttachmentFailure {
    pub sequence: u64,
    pub kind: TrackKind,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlaybackCache {
    pub fill_percent: Option<u8>,
    pub forward_bytes: u64,
    pub input_bytes_per_second: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Playback {
    /// File-opening policy is intent; `paused` remains native observed state.
    pub pause_when_open: bool,
    /// The requested color conversion, which outlives the current source.
    pub color_output: crate::color_output::ColorOutput,
    /// Playback History and other explicit playlists own their complete selection.
    pub explicit_playlist: bool,
    /// The current entry is the initial result of opening one local media file.
    pub folder_discovery_allowed: bool,
    pub generation: u64,
    pub phase: Phase,
    /// The native core is disconnecting clients after an engine-initiated quit.
    pub engine_shutdown: bool,
    /// Observed mpv idle state, distinct from a file ending or being replaced.
    pub idle_active: bool,
    /// Successful native reply for the latest application stop request.
    pub stopped_by: Option<u32>,
    pub file_feedback: FileFeedback,
    /// Version string from the loaded libmpv runtime, when that property is available.
    pub mpv_version: Option<String>,
    /// FFmpeg version reported by the loaded libmpv runtime, when available.
    pub ffmpeg_version: Option<String>,
    /// The engine's window pin option. The app owns the presentation window.
    pub window_on_top: Option<bool>,
    /// Fullscreen requested through the engine, separate from desktop confirmation.
    pub window_fullscreen: Option<bool>,
    /// Latest desktop fullscreen write covered by a native read.
    pub fullscreen_write_settled: u64,
    /// Scale requested through libmpv for the application-owned video window.
    pub window_scale: Option<f64>,
    /// Latest desktop scale write covered by a native read.
    pub window_scale_write_settled: u64,
    /// An effective mpv geometry option overrides the profile's initial placement.
    pub initial_window_geometry: Option<crate::window_resize::InitialGeometry>,
    pub mpv_console_available: bool,
    pub mpv_console_open: bool,
    pub mpv_console_keys_active: bool,
    pub mpv_statistics_keys: Arc<Vec<String>>,
    /// Observed libmpv filename-hashing policy for its watch-later files.
    pub ignore_path_in_watch_later_config: Option<bool>,
    /// Observed save-on-stop/quit policy; Stop writes watch-later only when enabled.
    pub save_position_on_quit: Option<bool>,
    /// Native commands or a completed load may have changed the saved position files.
    pub watch_later_revision: u64,
    pub position: Option<f64>,
    pub duration: Option<f64>,
    pub remaining_time: Option<f64>,
    pub scaled_remaining_time: Option<f64>,
    pub paused: bool,
    pub buffering: bool,
    pub seeking: bool,
    pub cache: PlaybackCache,
    /// Completed native seeks; retained across coalesced UI snapshots.
    pub completed_seeks: u64,
    /// Completed seeks associated with application navigation commands. Decoder
    /// refresh seeks remain in completed_seeks without creating a seek OSD.
    pub completed_navigation_seeks: u64,
    pub seekable: bool,
    pub volume: f64,
    /// The newest accepted user volume adjustment, retained across media changes.
    pub remembered_volume: Option<RememberedVolume>,
    pub muted: bool,
    pub speed: f64,
    pub audio_output: Option<String>,
    /// Currently selected libmpv output device ID, independently observed so
    /// menus reflect runtime changes and backend fallback behavior.
    pub audio_device: Option<String>,
    pub audio_devices: Arc<Vec<audio_preferences::OutputDevice>>,
    pub hardware_decoder: Option<String>,
    // Configured policy is separate from hwdec-current: unsupported codecs can
    // use software while the user's hardware-decoding switch remains enabled.
    pub hardware_decoding: Option<String>,
    pub video: Option<VideoParameters>,
    pub video_target: Option<VideoParameters>,
    pub video_output: Option<VideoParameters>,
    pub video_output_driver: Option<String>,
    pub software_screenshots: bool,
    /// Full picture placement as fractions of the native output surface.
    pub video_picture: Option<DisplayRect>,
    pub video_filters: Option<Vec<crop::VideoFilter>>,
    pub audio_filters: Option<Vec<crop::VideoFilter>>,
    pub video_aspect_override: Option<f64>,
    /// Exact requested aspect, separate from the numeric backend result. The
    /// reference retains this selection even when native parsing rejects it.
    pub video_aspect: video_controls::AspectRatio,
    /// Worker-dispatched aspect requests, including repeats and native failures.
    pub aspect_requests: u64,
    pub video_rotation: Option<i64>,
    pub deinterlace: Option<bool>,
    /// Native automatic filter activity, distinct from the configured option.
    pub deinterlace_active: Option<bool>,
    pub video_frame_info: Option<VideoFrameInfo>,
    /// Native successful captures, retained through snapshot coalescing.
    pub completed_screenshots: u64,
    pub latest_screenshot: Option<screenshot::Completion>,
    /// File writes acknowledged since the previous worker publication.
    pub screenshot_completions: Arc<[screenshot::Completion]>,
    /// Latest paused-frame snapshot for asynchronous OCR and selection overlays.
    pub captured_frame: FrameSlot,
    /// Capture requests settled in this media session, including rejected or
    /// failed requests. Consumers must not wait for successful pixels after failure.
    pub finished_frame_capture_requests: u64,
    /// Last pre-transition image retained while the next video initializes.
    pub transition_frame: FrameSlot,
    /// Monotonic start time for the incoming side of a native video handoff.
    pub incoming_transition_started_at: Option<Instant>,
    /// Properties requested by active player-scoped plugin event listeners.
    pub observed_mpv_properties: Arc<BTreeMap<String, serde_json::Value>>,
    /// Ordered native signals and requested property values retained across UI
    /// snapshot coalescing.
    pub mpv_events: Arc<VecDeque<MpvEventRecord>>,
    /// Monotonic sequence for native mpv event records in `mpv_events`.
    pub mpv_event_sequence: u64,
    /// Combined encoded size of property values retained in `mpv_events`.
    pub mpv_event_bytes: usize,
    pub video_equalizer: [Option<i64>; 5],
    /// Decoded gain curve for Riina's labeled native audio equalizer filter.
    pub audio_equalizer: Option<[f64; 10]>,
    /// Latest player equalizer edit covered by a completed native read.
    pub audio_equalizer_settled: u64,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub notices: EngineNotices,
    pub tracks: Arc<Vec<Track>>,
    /// Whether mpv reported the incoming file's track list, including an empty list.
    pub track_list_observed: bool,
    pub chapters: Arc<Vec<Chapter>>,
    pub chapter_index: Option<usize>,
    pub chapter_feedback: Option<ChapterFeedback>,
    pub filter_feedback: Option<FilterFeedback>,
    pub chapter_performer: Option<String>,
    pub playlist: PlaylistSnapshot,
    /// Rejected explicit external track attachment for this media generation.
    pub track_attachment_failure: Option<TrackAttachmentFailure>,
    /// ID from the decoder's start event, independent of playlist observation order.
    pub active_playlist_entry: Option<i64>,
    /// Latest completed user playlist edit for the player's transient OSD.
    pub playlist_feedback: Option<PlaylistFeedback>,
    /// libmpv does not expose whether its native shuffle order is active.
    pub playlist_shuffled: bool,
    pub audio_delay: f64,
    pub subtitle_delay: f64,
    pub subtitle_scale: Option<f64>,
    pub subtitle_font_size: Option<f64>,
    pub subtitle_font: Option<String>,
    pub subtitle_outline_size: Option<f64>,
    pub subtitle_text_color: Option<subtitle_color::SubtitleColor>,
    pub subtitle_border_color: Option<subtitle_color::SubtitleColor>,
    pub subtitle_shadow_color: Option<subtitle_color::SubtitleColor>,
    pub subtitle_bold: Option<bool>,
    pub subtitle_italic: Option<bool>,
    pub subtitle_blur: Option<f64>,
    pub subtitle_spacing: Option<f64>,
    pub subtitle_shadow_offset: Option<f64>,
    pub subtitle_position: Option<f64>,
    pub subtitle_visible: bool,
    pub secondary_subtitle_visible: Option<bool>,
    pub secondary_subtitle_delay: Option<f64>,
    pub secondary_subtitle_position: Option<f64>,
    pub subtitle_text: Option<String>,
    pub secondary_subtitle_text: Option<String>,
    pub loop_file: Option<String>,
    pub loop_playlist: Option<String>,
    pub ab_loop_a: Option<f64>,
    pub ab_loop_b: Option<f64>,
}

/// Captured pixels and the source metadata needed by their consumer.
#[derive(Debug, Clone, Default)]
pub struct FrameSlot {
    pub frame: Option<Arc<CapturedFrame>>,
    pub generation: Option<u64>,
    /// Counts successful native replies, including black frames that require a retry.
    pub revision: u64,
    pub captured_at: Option<Instant>,
}

impl FrameSlot {
    pub fn store(
        &mut self,
        frame: CapturedFrame,
        generation: Option<u64>,
        captured_at: Option<Instant>,
    ) {
        *self = Self {
            frame: Some(Arc::new(frame)),
            generation,
            revision: self.revision.wrapping_add(1),
            captured_at,
        };
    }

    fn clear(&mut self) {
        // Generations can change while the consumer is tracking this completion counter.
        *self = Self {
            revision: self.revision,
            ..Self::default()
        };
    }
}

pub const MAX_RETAINED_MPV_EVENTS: usize = 256;
const MAX_RETAINED_MPV_EVENT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MpvEventRecord {
    pub sequence: u64,
    pub media_generation: u64,
    pub name: Arc<str>,
    pub value: Option<Arc<serde_json::Value>>,
    bytes: usize,
}

impl Playback {
    /// The clearest description of the source that libmpv has published so far.
    pub fn color_source(&self) -> Option<&VideoParameters> {
        self.video
            .as_ref()
            .or(self.video_target.as_ref())
            .or(self.video_output.as_ref())
    }

    /// Prefer the file announced by START_FILE until the playlist flags settle.
    pub fn active_playlist_item(&self) -> Option<&PlaylistEntry> {
        match self.active_playlist_entry {
            Some(id) => self.playlist.entry_by_id(id),
            None => self.playlist.current(),
        }
    }

    /// The failure this state reports for the first time since `previous`.
    pub fn new_error(&self, previous: Option<&Self>) -> Option<&str> {
        let notice = self.notices.current()?;
        let seen = previous.and_then(|previous| previous.notices.all().last());
        (seen.map(|seen| seen.sequence) != Some(notice.sequence)).then_some(notice.message.as_str())
    }

    pub fn error(&self) -> Option<&str> {
        self.notices.current().map(|notice| notice.message.as_str())
    }

    pub fn record_mpv_event(&mut self, name: Arc<str>) {
        self.record_engine_notification(name, None, 0);
    }

    pub fn record_mpv_property(&mut self, name: String, value: serde_json::Value, bytes: usize) {
        let event: Arc<str> = format!("{name}.changed").into();
        Arc::make_mut(&mut self.observed_mpv_properties).insert(name, value.clone());
        self.record_engine_notification(event, Some(Arc::new(value)), bytes);
    }

    fn record_engine_notification(
        &mut self,
        name: Arc<str>,
        value: Option<Arc<serde_json::Value>>,
        bytes: usize,
    ) {
        if bytes > MAX_RETAINED_MPV_EVENT_BYTES {
            return;
        }
        self.mpv_event_sequence = self.mpv_event_sequence.wrapping_add(1).max(1);
        let events = Arc::make_mut(&mut self.mpv_events);
        while (events.len() >= MAX_RETAINED_MPV_EVENTS
            || self.mpv_event_bytes.saturating_add(bytes) > MAX_RETAINED_MPV_EVENT_BYTES)
            && let Some(oldest) = events.pop_front()
        {
            self.mpv_event_bytes = self.mpv_event_bytes.saturating_sub(oldest.bytes);
        }
        self.mpv_event_bytes += bytes;
        events.push_back(MpvEventRecord {
            sequence: self.mpv_event_sequence,
            media_generation: self.generation,
            name,
            value,
            bytes,
        });
    }
}

#[cfg(test)]
mod mpv_event_record_tests {
    use super::*;

    #[test]
    fn native_mpv_event_history_is_bounded_and_sequenced() {
        let mut playback = Playback::default();
        for index in 0..=MAX_RETAINED_MPV_EVENTS {
            playback.record_mpv_event(format!("event-{index}").into());
        }
        assert_eq!(playback.mpv_events.len(), MAX_RETAINED_MPV_EVENTS);
        assert_eq!(playback.mpv_events.front().unwrap().sequence, 2);
        assert_eq!(playback.mpv_events.back().unwrap().sequence, 257);
        assert_eq!(
            playback.mpv_events.back().unwrap().name.as_ref(),
            "event-256"
        );
    }

    #[test]
    fn plugin_property_retention_evicts_old_payloads_without_discarding_the_latest_value() {
        let mut playback = Playback::default();
        let payload = serde_json::Value::String("x".repeat(1024 * 1024 - 2));
        for _ in 0..5 {
            playback.record_mpv_property("metadata".into(), payload.clone(), 1024 * 1024);
        }
        assert_eq!(playback.mpv_event_bytes, MAX_RETAINED_MPV_EVENT_BYTES);
        assert_eq!(playback.mpv_events.len(), 4);
        assert_eq!(playback.mpv_events.front().unwrap().sequence, 2);
        assert_eq!(
            playback.observed_mpv_properties.get("metadata"),
            Some(&payload)
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubtitleStyleAvailability {
    pub text_controls: bool,
    pub ass_warning: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaMetadata<'a> {
    pub title: &'a str,
    pub artist: Option<&'a str>,
    pub album: Option<&'a str>,
}

impl Playback {
    pub fn current_chapter_index(&self) -> Option<usize> {
        self.chapter_index
            .filter(|index| *index < self.chapters.len())
    }

    /// A pointer can preview a chapter independently of the native playhead.
    pub fn chapter_at(&self, seconds: f64) -> Option<(usize, &Chapter)> {
        self.chapters
            .iter()
            .enumerate()
            .rfind(|(_, chapter)| chapter.time <= seconds)
    }

    /// The chapter menu checks the half-open interval at millisecond precision.
    pub fn chapter_menu_index(&self) -> Option<usize> {
        let position = self
            .position
            .filter(|time| time.is_finite() && *time >= 0.0)?;
        let millis = (position * 1000.0).trunc();
        self.chapters.iter().rposition(|chapter| {
            chapter.time.is_finite() && (chapter.time * 1000.0).trunc() <= millis
        })
    }

    pub fn file_metadata(&self) -> MediaMetadata<'_> {
        MediaMetadata {
            title: &self.title,
            artist: self.artist.as_deref(),
            album: self.album.as_deref(),
        }
    }

    pub fn music_metadata(&self) -> MediaMetadata<'_> {
        let mut metadata = self.file_metadata();
        if let Some(index) = self.current_chapter_index() {
            metadata.title = self.chapters[index]
                .title
                .as_deref()
                .unwrap_or(metadata.title);
            metadata.artist = self.chapter_performer.as_deref().or(metadata.artist);
        }
        metadata
    }

    /// Use post-filter output to compute displayed geometry and aspect ratio.
    pub fn display_video_parameters(&self) -> Option<&VideoParameters> {
        self.video_output
            .as_ref()
            .or(self.video.as_ref())
            .or(self.video_target.as_ref())
    }

    pub fn audio_status(&self) -> music_mode::AudioStatus {
        if self
            .playlist
            .current()
            .and_then(|entry| crate::media_reference::mpv_url_scheme(&entry.filename))
            .is_some_and(|scheme| !scheme.eq_ignore_ascii_case("file"))
        {
            return music_mode::AudioStatus::Video;
        }
        let mut has_audio_or_artwork = false;
        for track in self.tracks.iter() {
            match track.kind {
                TrackKind::Video if !track.albumart => return music_mode::AudioStatus::Video,
                TrackKind::Audio | TrackKind::Video => has_audio_or_artwork = true,
                _ => {}
            }
        }
        if has_audio_or_artwork {
            music_mode::AudioStatus::Audio
        } else {
            music_mode::AudioStatus::Unknown
        }
    }

    pub fn subtitle_style_availability(&self) -> SubtitleStyleAvailability {
        let mut any_selected = false;
        let mut any_text = false;
        let mut any_ass = false;
        for track in self.tracks.iter().filter(|track| {
            track.kind == TrackKind::Sub
                && track.selected
                && matches!(track.main_selection, Some(0 | 1))
        }) {
            any_selected = true;
            // Match the pinned pane's codec classification, including unknown
            // codecs as text, rather than guessing from filename extensions.
            any_text |= !matches!(
                track.codec.as_deref(),
                Some("hdmv_pgs_subtitle" | "dvb_subtitle")
            );
            any_ass |= track.codec.as_deref() == Some("ass");
        }
        SubtitleStyleAvailability {
            text_controls: !any_selected || any_text,
            ass_warning: any_ass,
        }
    }
    pub fn loop_mode(&self) -> LoopMode {
        LoopMode::observed(self.loop_file.as_deref(), self.loop_playlist.as_deref())
    }

    /// When the current file's first picture reached the video output.
    pub fn first_picture_at(&self) -> Option<Instant> {
        match self.file_feedback {
            FileFeedback::Restarted(at) => Some(at),
            _ => None,
        }
    }

    /// Whether the open video has a picture that can be captured.
    pub fn has_picture(&self) -> bool {
        self.video.is_some()
            && !matches!(self.phase, Phase::Loading | Phase::Stopped | Phase::Failed)
    }

    pub fn timeline_seekable(&self) -> bool {
        self.seekable && self.timeline_duration().is_some()
    }

    pub fn timeline_duration(&self) -> Option<f64> {
        self.duration
            .filter(|duration| duration.is_finite() && *duration > 0.0)
    }

    pub fn timeline_position(&self) -> Option<f64> {
        let duration = self.timeline_duration();
        if self.phase == Phase::Ended && duration.is_some() {
            // mpv leaves time-pos at the start of the last displayed frame.
            return duration;
        }
        self.position
            .filter(|time| time.is_finite())
            .map(|time| time.clamp(0.0, duration.unwrap_or(f64::MAX)))
    }

    pub fn confirmed_stop(&self, request: u32) -> bool {
        self.stopped_by == Some(request)
            && self.idle_active
            && self.phase == Phase::Stopped
            && self.active_playlist_entry.is_none()
            && (self.playlist.is_empty() || self.file_feedback == FileFeedback::StoppedByEngine)
    }

    pub fn ended_idle(&self) -> bool {
        self.phase == Phase::Ended && self.idle_active
    }

    pub fn stopped_idle_by_engine(&self) -> bool {
        self.idle_active
            && self.phase == Phase::Stopped
            && self.file_feedback == FileFeedback::StoppedByEngine
    }

    pub fn idle_for_finalization(&self) -> bool {
        self.ended_idle()
            || (self.stopped_idle_by_engine() && self.stopped_by.is_none())
            || (self.idle_active
                && self.phase == Phase::Failed
                && matches!(self.file_feedback, FileFeedback::OpenFailed { .. }))
            || (self.idle_active
                && self.phase == Phase::Stopped
                && self.stopped_by.is_none()
                && matches!(self.file_feedback, FileFeedback::OpenCancelled { .. }))
    }

    pub fn begin_load(&mut self) {
        let outgoing_generation = self.generation;
        self.generation += 1;
        self.incoming_transition_started_at = Some(Instant::now());
        self.phase = Phase::Loading;
        self.idle_active = false;
        self.stopped_by = None;
        self.active_playlist_entry = None;
        self.file_feedback = FileFeedback::Loading;
        self.position = None;
        self.duration = None;
        self.remaining_time = None;
        self.scaled_remaining_time = None;
        self.cache = PlaybackCache::default();
        self.title.clear();
        self.seekable = false;
        self.ab_loop_a = None;
        self.ab_loop_b = None;
        self.notices.clear_current();
        // Track IDs belong to one file; never offer a stale selector during replacement.
        self.tracks = Arc::default();
        self.track_list_observed = false;
        self.track_attachment_failure = None;
        self.chapters = Arc::default();
        self.chapter_index = None;
        self.chapter_feedback = None;
        self.filter_feedback = None;
        self.chapter_performer = None;
        self.subtitle_text = None;
        self.secondary_subtitle_text = None;
        self.video = None;
        self.artist = None;
        self.album = None;
        self.video_target = None;
        self.video_output = None;
        self.deinterlace_active = None;
        self.video_frame_info = None;
        self.latest_screenshot = None;
        self.captured_frame.clear();
        if self.transition_frame.generation != Some(outgoing_generation) {
            self.transition_frame.clear();
        }
    }

    pub fn reconcile(&mut self) {
        // A paused stream may still be caching: retain both facts, show buffering first.
        if matches!(
            self.phase,
            Phase::Playing | Phase::Paused | Phase::Buffering | Phase::Seeking
        ) {
            self.phase = if self.buffering {
                Phase::Buffering
            } else if self.seeking {
                Phase::Seeking
            } else if self.paused {
                Phase::Paused
            } else {
                Phase::Playing
            };
        }
    }
}

/// Approximate current-frame flags from mpv, separate from source parameters.
/// They can lag presentation; pixel validation must not rely on these alone.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VideoFrameInfo {
    pub interlaced: Option<bool>,
    #[serde(rename = "tff")]
    pub top_field_first: Option<bool>,
}

/// Effective source parameters, not the renderer's output/display color space.
/// mpv can publish only container dimensions before a decoded frame exists.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct VideoParameters {
    pub pixelformat: Option<String>,
    pub w: u32,
    pub h: u32,
    pub dw: Option<u32>,
    pub dh: Option<u32>,
    pub rotate: Option<i64>,
    pub colormatrix: Option<String>,
    pub colorlevels: Option<String>,
    pub primaries: Option<String>,
    pub gamma: Option<String>,
    #[serde(rename = "max-luma")]
    pub max_luma: Option<f64>,
    #[serde(rename = "min-luma")]
    pub min_luma: Option<f64>,
    #[serde(rename = "sig-peak")]
    pub signal_peak: Option<f64>,
}

impl VideoParameters {
    /// IINA v1.5.0 VideoView.isHDRVideo accepts PQ/HLG only with BT.2020 or P3.
    /// This classifies the source; a matching display/output route is a separate fact.
    pub fn is_hdr(&self) -> bool {
        matches!(self.gamma.as_deref(), Some("pq" | "hlg"))
            && matches!(self.primaries.as_deref(), Some("bt.2020" | "display-p3"))
    }

    /// Primaries that reach outside sRGB, as libmpv names them.
    pub fn is_wide_gamut(&self) -> bool {
        matches!(
            self.primaries.as_deref(),
            Some(
                "bt.2020"
                    | "display-p3"
                    | "dci-p3"
                    | "adobe"
                    | "prophoto"
                    | "cie1931"
                    | "v-gamut"
                    | "s-gamut"
                    | "aces-ap0"
                    | "aces-ap1"
            )
        )
    }

    #[cfg(test)]
    pub(crate) fn with_size(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod display_video_parameters_tests {
    use super::{Playback, VideoParameters};

    fn video(width: u32, height: u32) -> VideoParameters {
        VideoParameters::with_size(width, height)
    }

    #[test]
    fn display_geometry_uses_post_filter_output_and_falls_back_to_source_then_target() {
        let source = Playback {
            video: Some(video(320, 180)),
            video_target: Some(video(1920, 1080)),
            video_output: Some(video(640, 360)),
            ..Playback::default()
        };
        let displayed = source.display_video_parameters().unwrap();
        assert_eq!((displayed.w, displayed.h), (640, 360));

        let target = Playback {
            video_target: Some(video(1920, 1080)),
            ..Playback::default()
        };
        let displayed = target.display_video_parameters().unwrap();
        assert_eq!((displayed.w, displayed.h), (1920, 1080));
    }
}

pub fn time_label(seconds: Option<f64>) -> String {
    let Some(seconds) = seconds.filter(|s| s.is_finite() && *s >= 0.0) else {
        return "--:--".into();
    };
    let total = seconds.min(359_999_999.0) as u64;
    if total >= 3600 {
        format!("{}:{:02}:{:02}", total / 3600, total / 60 % 60, total % 60)
    } else {
        format!("{}:{:02}", total / 60, total % 60)
    }
}
