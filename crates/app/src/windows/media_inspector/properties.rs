//! Inspector fields that need a read from the active libmpv client.
use super::sample::Request;
use riina_mpv::{CommandSender, MpvPropertyFormat};
use riina_ui::{InspectorTab, InspectorText};
use slint::SharedString;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

pub(super) struct Field {
    pub(super) label: fn(&InspectorText<'_>) -> SharedString,
    pub(super) property: &'static str,
}

pub(super) const FILE: &[Field] = &[
    Field {
        label: |text| text.get_path_label(),
        property: "path",
    },
    Field {
        label: |text| text.get_size_label(),
        property: "file-size",
    },
    Field {
        label: |text| text.get_format_label(),
        property: "file-format",
    },
    Field {
        label: |text| text.get_chapters_label(),
        property: "chapters",
    },
    Field {
        label: |text| text.get_editions_label(),
        property: "editions",
    },
    Field {
        label: |text| text.get_title_label(),
        property: "media-title",
    },
    Field {
        label: |text| text.get_comment_label(),
        property: "metadata/by-key/comment",
    },
];

pub(super) const VIDEO: &[Field] = &[
    Field {
        label: |text| text.get_codec_label(),
        property: "current-tracks/video/codec",
    },
    Field {
        label: |text| text.get_codec_description_label(),
        property: "current-tracks/video/codec-desc",
    },
    Field {
        label: |text| text.get_decoder_label(),
        property: "hwdec-current",
    },
    Field {
        label: |text| text.get_pixel_format_label(),
        property: "video-params/pixelformat",
    },
    Field {
        label: |text| text.get_hardware_pixel_format_label(),
        property: "video-params/hw-pixelformat",
    },
    Field {
        label: |text| text.get_color_matrix_label(),
        property: "video-params/colormatrix",
    },
    Field {
        label: |text| text.get_primaries_label(),
        property: "video-params/primaries",
    },
    Field {
        label: |text| text.get_transfer_function_label(),
        property: "video-params/gamma",
    },
    Field {
        label: |text| text.get_signal_peak_label(),
        property: "video-params/sig-peak",
    },
    Field {
        label: |text| text.get_output_label(),
        property: "current-vo",
    },
    Field {
        label: |text| text.get_frame_rate_label(),
        property: "container-fps",
    },
    Field {
        label: |text| text.get_bit_rate_label(),
        property: "video-bitrate",
    },
];

pub(super) const AUDIO: &[Field] = &[
    Field {
        label: |text| text.get_codec_label(),
        property: "current-tracks/audio/codec-desc",
    },
    Field {
        label: |text| text.get_format_label(),
        property: "audio-params/format",
    },
    Field {
        label: |text| text.get_output_label(),
        property: "current-ao",
    },
    Field {
        label: |text| text.get_channels_label(),
        property: "audio-params/channels",
    },
    Field {
        label: |text| text.get_sample_rate_label(),
        property: "audio-params/samplerate",
    },
    Field {
        label: |text| text.get_bit_rate_label(),
        property: "audio-bitrate",
    },
];

pub(super) const STATUS: &[Field] = &[
    Field {
        label: |text| text.get_av_sync_label(),
        property: "avsync",
    },
    Field {
        label: |text| text.get_av_correction_label(),
        property: "total-avsync-change",
    },
    Field {
        label: |text| text.get_dropped_frames_label(),
        property: "frame-drop-count",
    },
    Field {
        label: |text| text.get_mistimed_frames_label(),
        property: "mistimed-frame-count",
    },
    Field {
        label: |text| text.get_display_refresh_label(),
        property: "display-fps",
    },
    Field {
        label: |text| text.get_estimated_video_rate_label(),
        property: "estimated-vf-fps",
    },
    Field {
        label: |text| text.get_estimated_display_rate_label(),
        property: "estimated-display-fps",
    },
];

pub(super) type Values = BTreeMap<String, Option<String>>;

pub(super) fn for_tab(tab: InspectorTab, track: Option<usize>, watches: &[String]) -> Vec<String> {
    let fields = |group: &[Field]| {
        group
            .iter()
            .map(|field| field.property.to_owned())
            .collect::<Vec<_>>()
    };
    match tab {
        InspectorTab::General => [fields(VIDEO), fields(AUDIO)].concat(),
        InspectorTab::Tracks => track.map_or_else(Vec::new, |index| {
            ["src-id", "decoder-desc"]
                .map(|key| format!("track-list/{index}/{key}"))
                .into()
        }),
        InspectorTab::File => [fields(FILE), vec!["filename".into()]].concat(),
        InspectorTab::Status => [fields(STATUS), watches.to_vec()].concat(),
    }
}

/// Read-only queries execute through the playback worker's acknowledged queue.
pub(super) fn read(
    sender: &CommandSender,
    properties: impl IntoIterator<Item = String>,
    request: &Request,
) -> Values {
    let deadline = Instant::now() + Duration::from_millis(750);
    let mut values = BTreeMap::new();
    for property in properties {
        if request.cancelled() || Instant::now() >= deadline {
            break;
        }
        values.entry(property).or_insert_with_key(|name| {
            sender
                .read_mpv_property(name, MpvPropertyFormat::Text, deadline)
                .ok()
                .and_then(|value| {
                    value
                        .as_str()
                        .filter(|text| !text.is_empty())
                        .map(str::to_owned)
                })
        });
    }
    values
}
