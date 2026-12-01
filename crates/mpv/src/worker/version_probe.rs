//! Query an installed engine's versions without opening a media or video surface.

use super::idle_probe::IdleProbe;
use crate::{EngineError, MpvPropertyFormat, client_request::Operation, ffi::event_id};
use std::{
    path::Path,
    time::{Duration, Instant},
};

pub struct EngineVersions {
    pub mpv: String,
    pub ffmpeg: String,
}

/// Read version properties from a short-lived libmpv client on a background thread.
pub fn read_engine_versions(library: &Path) -> Result<EngineVersions, EngineError> {
    let mut probe = IdleProbe::open(library)?;
    let handle = &mut probe.handle;

    for (id, name) in [(1, c"mpv-version"), (2, c"ffmpeg-version")] {
        handle.request_property(
            id,
            &Operation::Read {
                name: name.into(),
                format: MpvPropertyFormat::Text,
            },
        )?;
    }

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut responses = [None, None];
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        let Some(event) = handle.wait_timeout(remaining) else {
            break;
        };
        if event.id() != event_id::GET_PROPERTY_REPLY {
            continue;
        }
        let slot = match event.userdata() {
            1 => &mut responses[0],
            2 => &mut responses[1],
            _ => continue,
        };
        let value = event.client_reply()?;
        let text = value
            .as_str()
            .filter(|text| !text.is_empty())
            .ok_or_else(|| EngineError::Native {
                call: "mpv_get_property_async",
                message: "The engine returned no version text".into(),
            })?;
        *slot = Some(text.to_owned());
        if responses.iter().all(Option::is_some)
            && let [Some(mpv), Some(ffmpeg)] = responses
        {
            return Ok(EngineVersions { mpv, ffmpeg });
        }
    }
    Err(EngineError::ClientTimeout)
}
