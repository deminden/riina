//! Playback, window and output selection observations.

use super::{ObservedProperty, PropertyValue, format, loop_point};
use riina_core::Phase;

pub(super) static TRANSPORT: &[ObservedProperty] = &[
    property!(
        c"fullscreen",
        Flag,
        |state, flag| {
            state.window_fullscreen = Some(flag);
        },
        |state| {
            state.window_fullscreen = None;
        }
    ),
    property!(
        c"ontop",
        Flag,
        |state, flag| {
            state.window_on_top = Some(flag);
        },
        |state| {
            state.window_on_top = None;
        }
    ),
    property!(
        c"window-scale",
        Double,
        |state, value| {
            state.window_scale = Some(value);
        },
        |state| {
            state.window_scale = None;
        }
    ),
    property!(c"options/geometry", Text, |state, value| {
        if !value.is_empty() || state.initial_window_geometry.is_some() {
            // An explicit empty setting restores ordinary sizing. IINA also
            // falls back to ordinary sizing if it cannot interpret the value.
            state.initial_window_geometry =
                Some(riina_core::window_resize::parse_engine_geometry(&value).unwrap_or_default());
        }
    }),
    property!(
        c"idle-active",
        Flag,
        |state, flag| {
            state.idle_active = flag;
        },
        |state| {
            state.idle_active = false;
        }
    ),
    property!(
        c"options/load-console",
        Flag,
        |state, flag| {
            state.mpv_console_available = flag;
        },
        |state| {
            state.mpv_console_available = false;
        }
    ),
    property!(
        c"user-data/mpv/console/open",
        Flag,
        |state, flag| {
            state.mpv_console_open = flag;
        },
        |state| {
            state.mpv_console_open = false;
        }
    ),
    property!(
        c"time-pos",
        Double,
        |state, value| {
            state.position = (value >= 0.0).then_some(value);
        },
        |state| {
            state.position = None;
        }
    ),
    property!(
        c"duration",
        Double,
        |state, value| {
            state.duration = (value >= 0.0).then_some(value);
        },
        |state| {
            state.duration = None;
        }
    ),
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
    property!(
        c"paused-for-cache",
        Flag,
        |state, flag| {
            state.buffering = flag;
        },
        |state| {
            state.buffering = false;
        }
    ),
    property!(
        c"seeking",
        Flag,
        |state, flag| {
            state.seeking = flag;
        },
        |state| {
            state.seeking = false;
        }
    ),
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
    property!(
        c"ignore-path-in-watch-later-config",
        Flag,
        |state, flag| {
            state.ignore_path_in_watch_later_config = Some(flag);
        },
        |state| {
            state.ignore_path_in_watch_later_config = None;
        }
    ),
    property!(
        c"save-position-on-quit",
        Flag,
        |state, flag| {
            state.save_position_on_quit = Some(flag);
        },
        |state| {
            state.save_position_on_quit = None;
        }
    ),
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
    property!(
        c"mpv-version",
        Text,
        |state, value| {
            state.mpv_version = Some(value);
        },
        |state| {
            state.mpv_version = None;
        }
    ),
    property!(
        c"ffmpeg-version",
        Text,
        |state, value| {
            state.ffmpeg_version = Some(value);
        },
        |state| {
            state.ffmpeg_version = None;
        }
    ),
    property!(c"eof-reached", Flag, |state, flag| {
        if flag && state.phase.has_loaded_file() {
            state.phase = Phase::Ended;
        } else if !flag && state.phase == Phase::Ended {
            state.phase = Phase::Playing;
        }
    }),
    property!(
        c"current-ao",
        Text,
        |state, value| {
            state.audio_output = Some(value);
        },
        |state| {
            state.audio_output = None;
        }
    ),
    property!(
        c"audio-device",
        Text,
        |state, value| {
            state.audio_device = Some(value);
        },
        |state| {
            state.audio_device = None;
        }
    ),
];

pub(super) static LOOPS: &[ObservedProperty] = &[
    property!(
        c"loop-file",
        Text,
        |state, value| {
            state.loop_file = Some(value);
        },
        |state| {
            state.loop_file = None;
        }
    ),
    property!(
        c"loop-playlist",
        Text,
        |state, value| {
            state.loop_playlist = Some(value);
        },
        |state| {
            state.loop_playlist = None;
        }
    ),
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
