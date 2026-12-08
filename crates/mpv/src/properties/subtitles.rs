//! Subtitle presentation and audio/video synchronization observations.

use super::{ObservedProperty, PropertyValue, format};
use riina_core::subtitle_controls::SUBTITLE_POSITION_RANGE;

pub(super) static SUBTITLES: &[ObservedProperty] = &[
    property!(c"audio-delay", Double, |state, value| {
        state.audio_delay = value;
    }),
    property!(c"sub-delay", Double, |state, value| {
        state.subtitle_delay = value;
    }),
    property!(c"sub-visibility", Flag, |state, flag| {
        state.subtitle_visible = flag;
    }),
    property!(c"sub-scale", Double => Some(subtitle_scale) if |value| (0.0..=100.0).contains(&value)),
    property!(
        c"sub-pos",
        Double,
        |state, value| {
            state.subtitle_position = SUBTITLE_POSITION_RANGE.contains(&value).then_some(value);
        },
        |state| {
            state.subtitle_position = None;
        }
    ),
    property!(c"sub-font-size", Double => Some(subtitle_font_size) if |value| value > 0.0),
    property!(c"sub-outline-size", Double => Some(subtitle_outline_size) if |value| value >= 0.0),
    property!(c"sub-blur", Double => Some(subtitle_blur) if |value| (0.0..=20.0).contains(&value)),
    property!(c"sub-spacing", Double => Some(subtitle_spacing)),
    property!(c"sub-shadow-offset", Double => Some(subtitle_shadow_offset) if |value| value >= 0.0),
    property!(
        c"sub-color",
        Text,
        |state, value| {
            state.subtitle_text_color = riina_core::subtitle_color::SubtitleColor::from_mpv(&value);
        },
        |state| {
            state.subtitle_text_color = None;
        }
    ),
    property!(
        c"sub-outline-color",
        Text,
        |state, value| {
            state.subtitle_border_color =
                riina_core::subtitle_color::SubtitleColor::from_mpv(&value);
        },
        |state| {
            state.subtitle_border_color = None;
        }
    ),
    property!(
        c"sub-back-color",
        Text,
        |state, value| {
            state.subtitle_shadow_color =
                riina_core::subtitle_color::SubtitleColor::from_mpv(&value);
        },
        |state| {
            state.subtitle_shadow_color = None;
        }
    ),
    property!(c"sub-bold", Flag => Some(subtitle_bold)),
    property!(c"sub-italic", Flag => Some(subtitle_italic)),
    property!(
        c"sub-font",
        Text,
        |state, value| {
            state.subtitle_font =
                riina_core::subtitle_controls::valid_font_name(&value).then_some(value);
        },
        |state| {
            state.subtitle_font = None;
        }
    ),
    property!(c"secondary-sub-visibility", Flag => Some(secondary_subtitle_visible)),
    property!(c"secondary-sub-text", Text => Some(secondary_subtitle_text)),
    property!(c"secondary-sub-delay", Double => Some(secondary_subtitle_delay)),
    property!(
        c"secondary-sub-pos",
        Double,
        |state, value| {
            state.secondary_subtitle_position =
                SUBTITLE_POSITION_RANGE.contains(&value).then_some(value);
        },
        |state| {
            state.secondary_subtitle_position = None;
        }
    ),
    property!(c"sub-text", Text => Some(subtitle_text)),
];
