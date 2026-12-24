//! Format feedback in the receiving window's language, keeping media names verbatim.
use super::CaptionLayout;
use crate::{PlayerWindow, localized_number::format_up_to_six_decimals};
use riina_core::{
    AbLoopPoint, LoopMode, subtitle_controls::SubtitleLane, video_controls::Equalizer,
};
use riina_ui::PlaybackFeedbackText;
use slint::{ComponentHandle, SharedString};

#[derive(Debug, PartialEq)]
pub(super) enum Caption {
    Verbatim(String),
    Aspect(String),
    Paused(bool),
    Muted(bool),
    Volume(f64),
    Speed(f64),
    Deinterlace(bool),
    HardwareDecoding(bool),
    Equalizer(Equalizer, i64),
    Rotation(i64),
    SubtitleScale(f64),
    Crop(Option<String>),
    LoopMode(LoopMode),
    LoopPoint(AbLoopPoint, Option<f64>),
    LoopCleared,
    AudioDelay(f64),
    SubtitleDelay(SubtitleLane, f64),
    SubtitlePosition(SubtitleLane, f64),
    Subtitles(SubtitleLane, bool),
    Track(String, String),
    Stop,
    Chapter(String, usize),
    PlaylistAdded(usize),
    PlaylistCleared,
    FilterAdded(String),
    FilterRemoved,
}

impl Caption {
    pub(super) fn layout(&self) -> CaptionLayout {
        match self {
            Self::Verbatim(_) | Self::Chapter(..) | Self::Track(..) | Self::FilterAdded(_) => {
                CaptionLayout::Ellipsis
            }
            _ => CaptionLayout::Wrap,
        }
    }

    pub(super) fn render(&self, app: &PlayerWindow) -> SharedString {
        let text = app.global::<PlaybackFeedbackText>();
        match self {
            Self::Verbatim(title) => title.as_str().into(),
            Self::Aspect(ratio) => text.invoke_aspect(ratio.as_str().into()),
            Self::Paused(true) => text.get_pause(),
            Self::Paused(false) => text.get_resume(),
            Self::Muted(true) => text.get_mute(),
            Self::Muted(false) => text.get_unmute(),
            Self::Volume(volume) => text.invoke_volume(format!("{volume:.0}").into()),
            Self::Speed(speed) => text.invoke_speed(format_up_to_six_decimals(*speed).into()),
            Self::Deinterlace(enabled) => text.invoke_deinterlace(*enabled),
            Self::HardwareDecoding(enabled) => text.invoke_hardware_decoding(*enabled),
            Self::Equalizer(control, value) => text
                .invoke_labeled_value(equalizer_label(&text, *control), value.to_string().into()),
            Self::Rotation(value) => text.invoke_rotation(value.to_string().into()),
            Self::SubtitleScale(value) => {
                text.invoke_subtitle_scale(format_up_to_six_decimals(*value).into())
            }
            Self::Crop(value) => text.invoke_crop(value.as_deref().unwrap_or_default().into()),
            Self::LoopMode(mode) => text.invoke_loop_mode(match mode {
                LoopMode::Off => text.get_off(),
                LoopMode::File => text.get_file(),
                LoopMode::Playlist => text.get_playlist(),
            }),
            Self::LoopPoint(point, seconds) => {
                let point = match point {
                    AbLoopPoint::A => "A",
                    AbLoopPoint::B => "B",
                };
                let time =
                    seconds.map_or_else(String::new, |value| riina_core::time_label(Some(value)));
                text.invoke_loop_point(point.into(), time.into())
            }
            Self::LoopCleared => text.get_loop_cleared(),
            Self::AudioDelay(value) => text.invoke_audio_delay(delay(&text, *value)),
            Self::SubtitleDelay(lane, value) => {
                text.invoke_subtitle_delay(delay(&text, *value), *lane == SubtitleLane::Secondary)
            }
            Self::SubtitlePosition(lane, value) => text.invoke_subtitle_position(
                format_up_to_six_decimals(*value).into(),
                *lane == SubtitleLane::Secondary,
            ),
            Self::Subtitles(lane, visible) => {
                text.invoke_subtitles(*visible, *lane == SubtitleLane::Secondary)
            }
            Self::Track(label, title) => {
                text.invoke_labeled_value(label.as_str().into(), title.as_str().into())
            }
            Self::Stop => text.get_stop(),
            Self::Chapter(title, index) => text.invoke_chapter(chapter_title(&text, title, *index)),
            Self::PlaylistAdded(count) => text.invoke_playlist_added(count.to_string().into()),
            Self::PlaylistCleared => text.get_playlist_cleared(),
            Self::FilterAdded(name) => text.invoke_filter_added(name.as_str().into()),
            Self::FilterRemoved => text.get_filter_removed(),
        }
    }
}

/// Untitled chapters are named after their index.
pub(crate) fn chapter_title(
    text: &PlaybackFeedbackText<'_>,
    title: &str,
    index: usize,
) -> SharedString {
    if title.is_empty() {
        text.invoke_untitled_chapter(index.to_string().into())
    } else {
        title.into()
    }
}

fn equalizer_label(text: &PlaybackFeedbackText<'_>, control: Equalizer) -> SharedString {
    match control {
        Equalizer::Brightness => text.get_brightness(),
        Equalizer::Contrast => text.get_contrast(),
        Equalizer::Saturation => text.get_saturation(),
        Equalizer::Gamma => text.get_gamma(),
        Equalizer::Hue => text.get_hue(),
    }
}

fn delay(text: &PlaybackFeedbackText<'_>, seconds: f64) -> SharedString {
    let value = if seconds == 0.0 {
        SharedString::default()
    } else {
        format_up_to_six_decimals(seconds.abs()).into()
    };
    text.invoke_delay(value, seconds > 0.0)
}
