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
    property!(
        c"sub-scale",
        Double,
        |state, value| {
            state.subtitle_scale = (0.0..=100.0).contains(&value).then_some(value);
        },
        |state| {
            state.subtitle_scale = None;
        }
    ),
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
    property!(
        c"sub-font-size",
        Double,
        |state, value| {
            state.subtitle_font_size = (value > 0.0).then_some(value);
        },
        |state| {
            state.subtitle_font_size = None;
        }
    ),
    property!(
        c"sub-outline-size",
        Double,
        |state, value| {
            state.subtitle_outline_size = (value >= 0.0).then_some(value);
        },
        |state| {
            state.subtitle_outline_size = None;
        }
    ),
    property!(
        c"sub-blur",
        Double,
        |state, value| {
            state.subtitle_blur = (0.0..=20.0).contains(&value).then_some(value);
        },
        |state| {
            state.subtitle_blur = None;
        }
    ),
    property!(
        c"sub-spacing",
        Double,
        |state, value| {
            state.subtitle_spacing = Some(value);
        },
        |state| {
            state.subtitle_spacing = None;
        }
    ),
    property!(
        c"sub-shadow-offset",
        Double,
        |state, value| {
            state.subtitle_shadow_offset = (value >= 0.0).then_some(value);
        },
        |state| {
            state.subtitle_shadow_offset = None;
        }
    ),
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
    property!(
        c"sub-bold",
        Flag,
        |state, flag| {
            state.subtitle_bold = Some(flag);
        },
        |state| {
            state.subtitle_bold = None;
        }
    ),
    property!(
        c"sub-italic",
        Flag,
        |state, flag| {
            state.subtitle_italic = Some(flag);
        },
        |state| {
            state.subtitle_italic = None;
        }
    ),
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
    property!(
        c"secondary-sub-visibility",
        Flag,
        |state, flag| {
            state.secondary_subtitle_visible = Some(flag);
        },
        |state| {
            state.secondary_subtitle_visible = None;
        }
    ),
    property!(
        c"secondary-sub-text",
        Text,
        |state, value| {
            state.secondary_subtitle_text = Some(value);
        },
        |state| {
            state.secondary_subtitle_text = None;
        }
    ),
    property!(
        c"secondary-sub-delay",
        Double,
        |state, value| {
            state.secondary_subtitle_delay = Some(value);
        },
        |state| {
            state.secondary_subtitle_delay = None;
        }
    ),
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
    property!(
        c"sub-text",
        Text,
        |state, value| {
            state.subtitle_text = Some(value);
        },
        |state| {
            state.subtitle_text = None;
        }
    ),
];
