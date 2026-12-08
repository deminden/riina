//! Available outputs for application Settings, including before the first player.

use crate::{PreferencesWindow, audio_preferences, background::CancellableTask};
use riina_core::{audio_preferences::OutputDevice, sync::lock};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
};
use tokio::sync::oneshot::error::TryRecvError;

#[derive(Default)]
pub(super) struct Discovery {
    timer: Rc<crate::repeating_timer::RepeatingTimer>,
    idle: Rc<RefCell<Option<IdleCatalog>>>,
}

impl Discovery {
    pub(super) fn observe(
        &self,
        window: &PreferencesWindow,
        live_devices: impl Fn() -> Arc<Vec<OutputDevice>> + 'static,
    ) {
        let idle = Rc::downgrade(&self.idle);
        let read = move || {
            let live = live_devices();
            if !live.is_empty() {
                return live;
            }
            idle.upgrade().map_or_else(Arc::default, |idle| {
                let mut idle = idle.borrow_mut();
                let probe = idle.get_or_insert_with(IdleCatalog::start);
                lock(&probe.devices).clone()
            })
        };
        let devices = read();
        audio_preferences::refresh_devices(window, &devices);
        audio_preferences::observe_devices(window, &self.timer, devices, read);
    }

    pub(super) fn stop(&self) {
        self.timer.stop();
        self.idle.borrow_mut().take();
    }
}

struct IdleCatalog {
    devices: Arc<Mutex<Arc<Vec<OutputDevice>>>>,
    _worker: Option<CancellableTask>,
}

impl IdleCatalog {
    fn start() -> Self {
        let devices = Arc::<Mutex<Arc<Vec<OutputDevice>>>>::default();
        let latest = devices.clone();
        let worker = CancellableTask::spawn("idle-audio-devices", move |mut stop| {
            let library = crate::platform::playback_library();
            let result = riina_mpv::watch_audio_devices(
                &library,
                || !matches!(stop.try_recv(), Err(TryRecvError::Empty)),
                |devices| *lock(&latest) = devices,
            );
            if let Err(error) = result {
                crate::diagnostics::warn!(
                    "Could not discover audio devices before playback: {error}"
                );
            }
        });
        if let Err(error) = &worker {
            crate::diagnostics::warn!("Could not start audio device discovery: {error}");
        }
        Self {
            devices,
            _worker: worker.ok(),
        }
    }
}
