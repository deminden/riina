//! Read container information using a paused client without a presentation surface.

use super::local_probe::LocalProbe;
use crate::{
    MpvPropertyFormat, client_request::Operation, ffi::event_id, properties::metadata_value,
};
use std::{
    path::Path,
    time::{Duration, Instant},
};

const DURATION: u64 = 2;
const METADATA: u64 = 3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalMediaInfo {
    pub duration: Option<f64>,
    pub tags: Option<LocalMediaTags>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalMediaTags {
    pub title: String,
    pub artist: String,
}

/// Read a local file's duration and tags without changing the live player.
pub fn read_local_media_info(
    library: &Path,
    file: &Path,
    cancelled: impl Fn() -> bool,
) -> Option<LocalMediaInfo> {
    if cancelled() {
        return None;
    }
    let mut decoder = LocalProbe::open(
        library,
        file,
        // mpv opens the video decoder as well, but only the length and tags matter here.
        &[(c"vd-lavc-threads", c"1")],
    )?;
    let probe = &mut decoder.handle;
    let mut information = LocalMediaInfo::default();
    let mut remaining = 0;

    let deadline = Instant::now() + Duration::from_secs(3);
    while !cancelled() && Instant::now() < deadline {
        let Some(event) = probe.wait_timeout(Duration::from_millis(40)) else {
            continue;
        };
        match event.id() {
            event_id::FILE_LOADED => {
                for (id, name, format) in [
                    (DURATION, c"duration", MpvPropertyFormat::Number),
                    (METADATA, c"metadata", MpvPropertyFormat::Node),
                ] {
                    let read = Operation::Read {
                        name: name.into(),
                        format,
                    };
                    if probe.request_property(id, &read).is_ok() {
                        remaining += 1;
                    }
                }
                if remaining == 0 {
                    return Some(information);
                }
            }
            event_id::GET_PROPERTY_REPLY if matches!(event.userdata(), DURATION | METADATA) => {
                if let Ok(value) = event.client_reply() {
                    if event.userdata() == DURATION {
                        information.duration = value
                            .as_f64()
                            .filter(|seconds| seconds.is_finite() && *seconds > 0.0);
                    } else {
                        information.tags = playlist_tags(&value);
                    }
                }
                remaining -= 1;
                if remaining == 0 {
                    return Some(information);
                }
            }
            event_id::END_FILE | event_id::QUEUE_OVERFLOW => return None,
            event_id::COMMAND_REPLY if event.failed() => return None,
            _ => {}
        }
    }
    None
}

fn playlist_tags(value: &serde_json::Value) -> Option<LocalMediaTags> {
    let title = metadata_value(value, "title")?;
    let artist =
        metadata_value(value, "artist").or_else(|| metadata_value(value, "album_artist"))?;
    let (title, artist) = (title.trim(), artist.trim());
    (!title.is_empty() && !artist.is_empty()).then(|| LocalMediaTags {
        title: title.into(),
        artist: artist.into(),
    })
}
