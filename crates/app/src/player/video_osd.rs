//! Native-value feedback and reference-defined requested aspect feedback.
mod caption;
pub(crate) use caption::chapter_title;
mod observations;

use crate::platform::language::TrackLabels;
use caption::Caption;
use observations::changed_all;
use riina_core::{FilterChange, Phase, Playback};
use std::collections::VecDeque;

#[derive(Debug, PartialEq)]
pub(crate) enum Kind {
    Aspect,
    AbLoop,
    AudioDelay,
    Crop,
    Deinterlace,
    FileStart,
    Mute,
    PauseResume,
    Speed,
    Equalizer,
    HardwareDecoding,
    LoopMode,
    Rotation,
    SubtitleScale,
    Volume,
    SubtitleDelay,
    SubtitlePosition,
    SubtitleVisibility,
    SecondarySubtitleDelay,
    SecondarySubtitlePosition,
    SecondarySubtitleVisibility,
    Progress,
    Stop,
    Chapter,
    PlaylistAdd,
    PlaylistClear,
    QuickLut,
    FilterEdit,
    Track,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Message {
    pub kind: Kind,
    caption: Caption,
    pub detail: String,
    pub progress: Option<f32>,
}

pub(crate) enum Visibility {
    Normal,
    External,
    KeepStopped,
    Required,
}

pub(crate) enum CaptionLayout {
    Ellipsis,
    Wrap,
}

pub(crate) fn present(
    app: &crate::PlayerWindow,
    text: impl Into<slint::SharedString>,
    detail: impl Into<slint::SharedString>,
    progress: Option<f32>,
    visibility: Visibility,
    layout: CaptionLayout,
) {
    if !matches!(visibility, Visibility::Required)
        && !super::presentation::playback_osd_allowed(app)
    {
        return;
    }
    app.set_video_osd_request_feedback(matches!(visibility, Visibility::KeepStopped));
    let osd = app.osd_state();
    osd.set_video_osd_text(text.into());
    osd.set_video_osd_wrap_text(matches!(layout, CaptionLayout::Wrap));
    osd.set_video_osd_detail(detail.into());
    osd.set_video_osd_progress(progress.unwrap_or(-1.0));
    osd.set_video_osd_required(matches!(visibility, Visibility::Required));
    osd.set_video_osd_external(matches!(visibility, Visibility::External));
    app.control_actions().invoke_show_video_osd();
}

impl Message {
    pub(crate) fn caption(&self, app: &crate::PlayerWindow) -> slint::SharedString {
        self.caption.render(app)
    }

    pub(crate) fn present(self, app: &crate::PlayerWindow) {
        let visibility = if self.kind == Kind::Aspect {
            Visibility::KeepStopped
        } else {
            Visibility::Normal
        };
        present(
            app,
            self.caption(app),
            self.detail,
            self.progress,
            visibility,
            self.caption.layout(),
        );
    }
}

pub(crate) fn progress_message(position: Option<f64>, duration: Option<f64>) -> Option<Message> {
    let position = position.filter(|value| value.is_finite() && *value >= 0.0)?;
    let duration = duration.filter(|value| value.is_finite() && *value > 0.0)?;
    Some(Message {
        kind: Kind::Progress,
        caption: Caption::Verbatim(format!(
            "{} / {}",
            precise_time_label(position),
            precise_time_label(duration)
        )),
        detail: String::new(),
        progress: Some((position / duration).clamp(0.0, 1.0) as f32),
    })
}

fn precise_time_label(seconds: f64) -> String {
    let total_milliseconds = (seconds * 1000.0).round().min(u64::MAX as f64) as u64;
    let total_seconds = total_milliseconds / 1000;
    let milliseconds = total_milliseconds % 1000;
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}.{milliseconds:03}")
    } else {
        format!("{minutes}:{seconds:02}.{milliseconds:03}")
    }
}

pub(crate) enum ActionFeedback {
    Stop,
    /// The title, or nothing for a chapter known only by its index.
    Chapter(String, usize),
    PlaylistAdded(usize),
    PlaylistCleared,
}

pub(crate) fn action_message(action: ActionFeedback) -> Message {
    let (kind, caption) = match action {
        ActionFeedback::Stop => (Kind::Stop, Caption::Stop),
        ActionFeedback::Chapter(title, index) => (Kind::Chapter, Caption::Chapter(title, index)),
        ActionFeedback::PlaylistAdded(count) => (Kind::PlaylistAdd, Caption::PlaylistAdded(count)),
        ActionFeedback::PlaylistCleared => (Kind::PlaylistClear, Caption::PlaylistCleared),
    };
    Message {
        kind,
        caption,
        detail: String::new(),
        progress: None,
    }
}

/// The file-start message for `title`, unless the OSD is unavailable or the
/// user turned file-start messages off.
pub(crate) fn file_start_message(
    title: &str,
    osd_allowed: bool,
    suppressed: OsdSuppression,
) -> Option<Message> {
    (osd_allowed && !suppressed.file_start && !title.is_empty()).then(|| Message {
        kind: Kind::FileStart,
        caption: Caption::Verbatim(title.to_owned()),
        detail: String::new(),
        progress: None,
    })
}

/// OSD message categories the user turned off in Settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OsdSuppression {
    pub(crate) file_start: bool,
    pub(crate) speed: bool,
    pub(crate) pause_resume: bool,
}

#[derive(Default)]
pub(crate) struct VideoOsd {
    pub(in crate::player) external_generation: Option<u64>,
    previous: Option<Playback>,
    disable_speed: bool,
    disable_pause_resume: bool,
    volume_limit: f64,
    track_labels: TrackLabels,
    pending: VecDeque<Message>,
}

impl VideoOsd {
    pub(crate) fn new(suppressed: OsdSuppression, track_labels: TrackLabels) -> Self {
        let OsdSuppression {
            speed: disable_speed,
            pause_resume: disable_pause_resume,
            ..
        } = suppressed;
        Self {
            disable_speed,
            disable_pause_resume,
            volume_limit: 100.0,
            track_labels,
            ..Default::default()
        }
    }

    pub(crate) fn set_volume_limit(&mut self, limit: f64) {
        if limit.is_finite() && limit > 0.0 {
            self.volume_limit = limit;
        }
    }

    pub(crate) fn set_disable_speed(&mut self, disabled: bool) {
        self.disable_speed = disabled;
        if disabled {
            self.pending.retain(|message| message.kind != Kind::Speed);
        }
    }

    pub(crate) fn set_disable_pause_resume(&mut self, disabled: bool) {
        self.disable_pause_resume = disabled;
        if disabled {
            self.pending
                .retain(|message| message.kind != Kind::PauseResume);
        }
    }

    pub(crate) fn observe(&mut self, state: &Playback) -> Option<Message> {
        if self.previous.as_ref().is_some_and(|previous| {
            previous.generation != state.generation
                || matches!(state.phase, Phase::Loading | Phase::Stopped | Phase::Failed)
        }) {
            self.pending.clear();
        }
        // Ignore the suppressed category before choosing a message. Filtering
        // only afterwards would swallow a hardware change coalesced with speed.
        if self.disable_speed
            && let Some(previous) = &mut self.previous
        {
            previous.speed = state.speed;
        }
        if self.disable_pause_resume
            && let Some(previous) = &mut self.previous
        {
            previous.paused = state.paused;
        }
        // File startup changes the observed track selection and other controls.
        // Update the baseline without replacing the file or playlist message.
        let mut messages = if state
            .file_feedback
            .suppresses_changes(std::time::Instant::now())
        {
            self.pending.clear();
            Vec::new()
        } else {
            changed_all(self.previous.as_ref(), state, &self.track_labels)
        };
        if let Some(previous) = &self.previous
            && observations::same_playback(previous, state)
            && let Some(feedback) = &state.chapter_feedback
            && previous
                .chapter_feedback
                .as_ref()
                .is_none_or(|old| old.sequence != feedback.sequence)
        {
            messages.push(action_message(ActionFeedback::Chapter(
                feedback.title.to_string(),
                feedback.index,
            )));
        }
        if let Some(previous) = &self.previous
            && observations::same_playback(previous, state)
            && let Some(feedback) = &state.filter_feedback
            && previous
                .filter_feedback
                .as_ref()
                .is_none_or(|old| old.sequence < feedback.sequence)
        {
            messages.push(Message {
                kind: Kind::FilterEdit,
                caption: match &feedback.change {
                    FilterChange::Added(name) => Caption::FilterAdded(name.to_string()),
                    FilterChange::Removed => Caption::FilterRemoved,
                },
                detail: String::new(),
                progress: None,
            });
        }
        for message in &mut messages {
            if message.kind == Kind::Volume && state.volume.is_finite() {
                message.progress = Some((state.volume / self.volume_limit).clamp(0.0, 1.0) as f32);
            }
        }
        // Catalog caches intentionally ignore clock/settings-only snapshots.
        // Consume every observation here, retaining only feedback fields so a
        // prior edit cannot repeatedly mask a later edit or restart its timer.
        self.previous = Some(Playback {
            generation: state.generation,
            phase: state.phase,
            paused: state.paused,
            volume: state.volume,
            muted: state.muted,
            speed: state.speed,
            hardware_decoding: state.hardware_decoding.clone(),
            video_equalizer: state.video_equalizer,
            video_aspect: state.video_aspect.clone(),
            aspect_requests: state.aspect_requests,
            deinterlace: state.deinterlace,
            video_rotation: state.video_rotation,
            video: state.video.clone(),
            video_filters: state.video_filters.clone(),
            subtitle_scale: state.subtitle_scale,
            loop_file: state.loop_file.clone(),
            loop_playlist: state.loop_playlist.clone(),
            ab_loop_a: state.ab_loop_a,
            ab_loop_b: state.ab_loop_b,
            chapter_feedback: state.chapter_feedback.clone(),
            filter_feedback: state.filter_feedback.clone(),
            tracks: state.tracks.clone(),
            audio_delay: state.audio_delay,
            subtitle_delay: state.subtitle_delay,
            subtitle_position: state.subtitle_position,
            subtitle_visible: state.subtitle_visible,
            secondary_subtitle_visible: state.secondary_subtitle_visible,
            secondary_subtitle_delay: state.secondary_subtitle_delay,
            secondary_subtitle_position: state.secondary_subtitle_position,
            ..Default::default()
        });
        // Re-enabling feedback must not replay a suppressed change, and a
        // coalesced native snapshot must retain each independent message.
        let messages_waiting_for_display = !self.pending.is_empty();
        self.pending.extend(
            messages
                .into_iter()
                .filter(|message| !(self.disable_speed && message.kind == Kind::Speed)),
        );
        if messages_waiting_for_display {
            None
        } else {
            self.pending.pop_front()
        }
    }

    pub(crate) fn take_pending(&mut self) -> Option<Message> {
        self.pending.pop_front()
    }

    pub(crate) fn clear_pending(&mut self) {
        self.pending.clear();
    }
}

#[cfg(test)]
fn changed(previous: Option<&Playback>, state: &Playback) -> Option<Message> {
    observations::changed_one(previous, state, &TrackLabels::default())
}

#[cfg(test)]
mod tests;
