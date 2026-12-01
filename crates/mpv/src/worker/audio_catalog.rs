//! Observe device discovery without starting playback.

use super::idle_probe::IdleProbe;
use crate::{
    EngineError,
    ffi::{event_id, format},
};
use riina_core::{Playback, audio_preferences::OutputDevice};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

const CANCELLATION_INTERVAL: Duration = Duration::from_millis(100);
const INITIAL_DISCOVERY_LIMIT: Duration = Duration::from_secs(2);
const DEVICE_LIST: u64 = 1;

/// Run on a background thread. The observer publishes owned copies of the
/// catalog and releases its libmpv client when cancellation is requested.
pub fn watch_audio_devices(
    library: &Path,
    mut cancelled: impl FnMut() -> bool,
    mut publish: impl FnMut(Arc<Vec<OutputDevice>>),
) -> Result<(), EngineError> {
    if cancelled() {
        return Ok(());
    }
    let mut probe = IdleProbe::open(library)?;
    let handle = &mut probe.handle;
    handle.observe(DEVICE_LIST, c"audio-device-list", format::NODE)?;
    let mut state = Playback::default();
    let started = Instant::now();
    let mut last = Arc::<Vec<OutputDevice>>::default();
    while !cancelled() {
        if last.is_empty() && started.elapsed() >= INITIAL_DISCOVERY_LIMIT {
            return Err(EngineError::ClientTimeout);
        }
        let Some(event) = handle.wait_timeout(CANCELLATION_INTERVAL) else {
            continue;
        };
        match event.id() {
            event_id::SHUTDOWN => return Ok(()),
            event_id::PROPERTY_CHANGE if event.userdata() == DEVICE_LIST => {
                event.apply_property(&mut state);
                let devices = &state.audio_devices;
                if !devices.is_empty() && devices != &last && !cancelled() {
                    last = devices.clone();
                    publish(last.clone());
                }
            }
            _ => {}
        }
    }
    Ok(())
}
