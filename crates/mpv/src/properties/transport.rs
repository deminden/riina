//! Playback, window and output selection observations.

use super::{ObservedProperty, PropertyValue, format, loop_point};
use riina_core::Phase;

pub(super) static TRANSPORT: &[ObservedProperty] = &[
    property!(c"fullscreen", Flag => Some(window_fullscreen)),
    property!(c"ontop", Flag => Some(window_on_top)),
    property!(c"window-scale", Double => Some(window_scale)),
    property!(c"options/geometry", Text, |state, value| {
        if !value.is_empty() || state.initial_window_geometry.is_some() {
            // An explicit empty setting restores ordinary sizing. IINA also
            // falls back to ordinary sizing if it cannot interpret the value.
            state.initial_window_geometry =
                Some(riina_core::window_resize::parse_engine_geometry(&value).unwrap_or_default());
        }
    }),
    property!(c"idle-active", Flag => idle_active, reset false),
    property!(c"options/load-console", Flag => mpv_console_available, reset false),
    property!(c"user-data/mpv/console/open", Flag => mpv_console_open, reset false),
    property!(c"time-pos", Double => Some(position) if |value| value >= 0.0),
    property!(c"duration", Double => Some(duration) if |value| value >= 0.0),
    property!(
        c"time-remaining",
        Double,
        |state, value| {
            state.remaining_time = value.is_finite().then_some(value.max(0.0));
        },
        |state| {
            state.remaining_time = None;
        }
    ),
    property!(
        c"playtime-remaining",
        Double,
        |state, value| {
            state.scaled_remaining_time = value.is_finite().then_some(value.max(0.0));
        },
        |state| {
            state.scaled_remaining_time = None;
        }
    ),
    property!(c"pause", Flag, |state, flag| {
        state.paused = flag;
    }),
    property!(c"paused-for-cache", Flag => buffering, reset false),
    property!(c"seeking", Flag => seeking, reset false),
    property!(
        c"cache-buffering-state",
        Integer,
        |state, value| {
            state.cache.fill_percent = u8::try_from(value).ok().filter(|percent| *percent <= 100);
        },
        |state| {
            state.cache.fill_percent = None;
        }
    ),
    property!(
        c"demuxer-cache-state",
        Node,
        |state, value| {
            state.cache.forward_bytes = value["fw-bytes"].as_u64().unwrap_or_default();
            state.cache.input_bytes_per_second =
                value["raw-input-rate"].as_u64().unwrap_or_default();
        },
        |state| {
            state.cache.forward_bytes = 0;
            state.cache.input_bytes_per_second = 0;
        }
    ),
    property!(c"seekable", Flag, |state, flag| {
        state.seekable = flag;
    }),
    property!(c"ignore-path-in-watch-later-config", Flag => Some(ignore_path_in_watch_later_config)),
    property!(c"save-position-on-quit", Flag => Some(save_position_on_quit)),
    property!(c"volume", Double, |state, value| {
        state.volume = value;
    }),
    property!(c"mute", Flag, |state, flag| {
        state.muted = flag;
    }),
    property!(c"speed", Double, |state, value| {
        state.speed = value;
    }),
    property!(c"media-title", Text, |state, value| {
        state.title = value;
    }),
    property!(c"mpv-version", Text => Some(mpv_version)),
    property!(c"ffmpeg-version", Text => Some(ffmpeg_version)),
    property!(c"eof-reached", Flag, |state, flag| {
        if flag && state.phase.has_loaded_file() {
            state.phase = Phase::Ended;
        } else if !flag && state.phase == Phase::Ended {
            state.phase = Phase::Playing;
        }
    }),
    property!(c"current-ao", Text => Some(audio_output)),
    property!(c"audio-device", Text => Some(audio_device)),
];

pub(super) static LOOPS: &[ObservedProperty] = &[
    property!(c"loop-file", Text => Some(loop_file)),
    property!(c"loop-playlist", Text => Some(loop_playlist)),
    property!(
        c"ab-loop-a",
        Node,
        |state, value| {
            state.ab_loop_a = loop_point(&value);
        },
        |state| {
            state.ab_loop_a = None;
        }
    ),
    property!(
        c"ab-loop-b",
        Node,
        |state, value| {
            state.ab_loop_b = loop_point(&value);
        },
        |state| {
            state.ab_loop_b = None;
        }
    ),
];
