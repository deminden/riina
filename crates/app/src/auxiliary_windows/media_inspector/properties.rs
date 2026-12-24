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

const fn field(label: fn(&InspectorText<'_>) -> SharedString, property: &'static str) -> Field {
    Field { label, property }
}

pub(super) const FILE: &[Field] = &[
    field(|text| text.get_path_label(), "path"),
    field(|text| text.get_size_label(), "file-size"),
    field(|text| text.get_format_label(), "file-format"),
    field(|text| text.get_chapters_label(), "chapters"),
    field(|text| text.get_editions_label(), "editions"),
    field(|text| text.get_title_label(), "media-title"),
    field(|text| text.get_comment_label(), "metadata/by-key/comment"),
];

pub(super) const VIDEO: &[Field] = &[
    field(|text| text.get_codec_label(), "current-tracks/video/codec"),
    field(
        |text| text.get_codec_description_label(),
        "current-tracks/video/codec-desc",
    ),
    field(|text| text.get_decoder_label(), "hwdec-current"),
    field(
        |text| text.get_pixel_format_label(),
        "video-params/pixelformat",
    ),
    field(
        |text| text.get_hardware_pixel_format_label(),
        "video-params/hw-pixelformat",
    ),
    field(
        |text| text.get_color_matrix_label(),
        "video-params/colormatrix",
    ),
    field(|text| text.get_primaries_label(), "video-params/primaries"),
    field(
        |text| text.get_transfer_function_label(),
        "video-params/gamma",
    ),
    field(|text| text.get_signal_peak_label(), "video-params/sig-peak"),
    field(|text| text.get_output_label(), "current-vo"),
    field(|text| text.get_frame_rate_label(), "container-fps"),
    field(|text| text.get_bit_rate_label(), "video-bitrate"),
];

pub(super) const AUDIO: &[Field] = &[
    field(
        |text| text.get_codec_label(),
        "current-tracks/audio/codec-desc",
    ),
    field(|text| text.get_format_label(), "audio-params/format"),
    field(|text| text.get_output_label(), "current-ao"),
    field(|text| text.get_channels_label(), "audio-params/channels"),
    field(
        |text| text.get_sample_rate_label(),
        "audio-params/samplerate",
    ),
    field(|text| text.get_bit_rate_label(), "audio-bitrate"),
];

pub(super) const STATUS: &[Field] = &[
    field(|text| text.get_av_sync_label(), "avsync"),
    field(|text| text.get_av_correction_label(), "total-avsync-change"),
    field(|text| text.get_dropped_frames_label(), "frame-drop-count"),
    field(
        |text| text.get_mistimed_frames_label(),
        "mistimed-frame-count",
    ),
    field(|text| text.get_display_refresh_label(), "display-fps"),
    field(
        |text| text.get_estimated_video_rate_label(),
        "estimated-vf-fps",
    ),
    field(
        |text| text.get_estimated_display_rate_label(),
        "estimated-display-fps",
    ),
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
