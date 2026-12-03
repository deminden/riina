//! Track catalogs, metadata and video output observations.

use super::{
    ObservedProperty, PropertyValue, apply_audio_filters, decode_audio_devices, decode_playlist,
    format, metadata_value, picture_from_osd, video_parameters,
};
use riina_core::video_controls::Equalizer;

macro_rules! equalizer {
    ($name:literal, $control:ident) => {
        property!(
            $name,
            Integer,
            |state, value| {
                state.video_equalizer[Equalizer::$control.index()] =
                    (-100..=100).contains(&value).then_some(value);
            },
            |state| {
                state.video_equalizer[Equalizer::$control.index()] = None;
            }
        )
    };
}

pub(super) static MEDIA: &[ObservedProperty] = &[
    property!(
        c"hwdec-current",
        Text,
        |state, value| {
            state.hardware_decoder = Some(value);
        },
        |state| {
            state.hardware_decoder = None;
        }
    ),
    property!(
        c"hwdec",
        Text,
        |state, value| {
            state.hardware_decoding = Some(value);
        },
        |state| {
            state.hardware_decoding = None;
        }
    ),
    property!(
        c"vf",
        Node,
        |state, value| {
            state.video_filters = Some(serde_json::from_value(value).map_err(|e| e.to_string())?);
        },
        |state| {
            state.video_filters = None;
        }
    ),
    property!(
        c"af",
        Node,
        |state, value| {
            apply_audio_filters(state, value)?;
        },
        |state| {
            state.audio_equalizer = None;
            state.audio_filters = None;
        }
    ),
    property!(
        c"track-list",
        Node,
        |state, value| {
            state.tracks = serde_json::from_value::<Vec<_>>(value)
                .map_err(|e| e.to_string())?
                .into();
            state.track_list_observed = true;
        },
        |state| {
            state.tracks = Default::default();
        }
    ),
    property!(
        c"chapter-list",
        Node,
        |state, value| {
            state.chapters = serde_json::from_value::<Vec<_>>(value)
                .map_err(|e| e.to_string())?
                .into();
        },
        |state| {
            state.chapters = Default::default();
        }
    ),
    property!(
        c"chapter",
        Integer,
        |state, value| {
            state.chapter_index = usize::try_from(value).ok();
        },
        |state| {
            state.chapter_index = None;
        }
    ),
    property!(
        c"chapter-metadata",
        Node,
        |state, value| {
            state.chapter_performer = metadata_value(&value, "performer");
        },
        |state| {
            state.chapter_performer = None;
        }
    ),
    property!(
        c"playlist",
        Node,
        |state, value| {
            state.playlist = decode_playlist(value)?;
        },
        |state| {
            state.playlist = Default::default();
        }
    ),
    property!(
        c"audio-device-list",
        Node,
        |state, value| {
            state.audio_devices = decode_audio_devices(value)?.into();
        },
        |state| {
            state.audio_devices = Default::default();
        }
    ),
    property!(
        c"video-params",
        Node,
        |state, value| {
            state.video = video_parameters(value)?;
        },
        |state| {
            state.video = None;
        }
    ),
    property!(
        c"video-target-params",
        Node,
        |state, value| {
            state.video_target = video_parameters(value)?;
        },
        |state| {
            state.video_target = None;
        }
    ),
    property!(
        c"metadata",
        Node,
        |state, value| {
            state.artist = metadata_value(&value, "artist");
            state.album = metadata_value(&value, "album");
        },
        |state| {
            state.artist = None;
            state.album = None;
        }
    ),
    property!(
        c"video-aspect-override",
        Double,
        |state, value| {
            state.video_aspect_override = Some(value);
        },
        |state| {
            state.video_aspect_override = None;
        }
    ),
    property!(
        c"video-rotate",
        Integer,
        |state, value| {
            state.video_rotation = Some(value);
        },
        |state| {
            state.video_rotation = None;
        }
    ),
    property!(
        c"deinterlace",
        Text,
        |state, value| {
            state.deinterlace = match value.as_str() {
                "yes" => Some(true),
                "no" => Some(false),
                _ => None,
            }
        },
        |state| {
            state.deinterlace = None;
        }
    ),
    property!(
        c"deinterlace-active",
        Flag,
        |state, flag| {
            state.deinterlace_active = Some(flag);
        },
        |state| {
            state.deinterlace_active = None;
        }
    ),
    property!(
        c"video-frame-info",
        Node,
        |state, value| {
            state.video_frame_info =
                if value.is_null() || value.as_object().is_some_and(|map| map.is_empty()) {
                    None
                } else {
                    Some(serde_json::from_value(value).map_err(|e| e.to_string())?)
                };
        },
        |state| {
            state.video_frame_info = None;
        }
    ),
    property!(
        c"video-out-params",
        Node,
        |state, value| {
            state.video_output = video_parameters(value)?;
        },
        |state| {
            state.video_output = None;
        }
    ),
    property!(
        c"current-vo",
        Text,
        |state, value| {
            state.video_output_driver = Some(value);
        },
        |state| {
            state.video_output_driver = None;
        }
    ),
    property!(
        c"screenshot-sw",
        Flag,
        |state, value| {
            state.software_screenshots = value;
        },
        |state| {
            state.software_screenshots = false;
        }
    ),
    property!(
        c"osd-dimensions",
        Node,
        |state, value| {
            state.video_picture = picture_from_osd(&value);
        },
        |state| {
            state.video_picture = None;
        }
    ),
    equalizer!(c"brightness", Brightness),
    equalizer!(c"contrast", Contrast),
    equalizer!(c"saturation", Saturation),
    equalizer!(c"gamma", Gamma),
    equalizer!(c"hue", Hue),
];
