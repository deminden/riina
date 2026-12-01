//! Publish committed audio preferences and retry writes to a busy player.

use super::{PlayerPreferences, ProfilePlayback, ProfilePlaybackBinding};
use riina_core::{
    Command,
    audio_preferences::{LiveOption, OutputDevice},
};
use std::sync::Arc;
use std::{path::Path, rc::Rc, time::Duration};

impl PlayerPreferences {
    fn remove_pending_audio(&self, edits: &[LiveOption]) {
        let mut pending = self.pending_audio.borrow_mut();
        let changes_driver =
            |option: &LiveOption| matches!(option, LiveOption::OutputDriver { .. });
        if edits.iter().any(changes_driver) && pending.iter().any(changes_driver) {
            // These device choices depended on a driver the engine never received.
            pending.retain(|option| !matches!(option, LiveOption::PreferredDevice(_)));
        }
        pending.retain(|option| !edits.iter().any(|edit| option.same_setting(edit)));
        if pending.is_empty() {
            self.retry_audio.stop();
        }
    }

    pub(super) fn apply_pending_audio(self: &Rc<Self>) {
        self.retry_audio.stop();
        let edits = self.pending_audio.borrow().clone();
        if edits.is_empty() || self.context.app().is_none() {
            return;
        }
        match self
            .context
            .commands()
            .send(Command::SetAudioOptions(edits))
        {
            Ok(()) => self.pending_audio.borrow_mut().clear(),
            Err(riina_mpv::EngineError::QueueFull) => {
                let player = Rc::downgrade(self);
                self.retry_audio.start(
                    slint::TimerMode::SingleShot,
                    Duration::from_millis(50),
                    move || {
                        if let Some(player) = player.upgrade() {
                            player.apply_pending_audio();
                        }
                    },
                );
            }
            Err(error) => {
                self.pending_audio.borrow_mut().clear();
                self.context.report(error);
            }
        }
    }
}

impl ProfilePlaybackBinding {
    pub(crate) fn publish_audio(&self, options: &[LiveOption]) {
        self.profile.publish_audio(
            self.player.context.preferences_path(),
            Some(&self.player),
            options,
        );
    }

    pub(crate) fn publish_audio_output(&self, output: LiveOption) {
        // A route change can reopen the audio output. Publish after the save
        // and include the originating player in the delivery.
        self.profile
            .publish_audio(self.player.context.preferences_path(), None, &[output]);
    }
}

impl ProfilePlayback {
    #[cfg(target_os = "macos")]
    pub(in super::super) fn adopt_application_audio(&self, path: &Path, options: &[LiveOption]) {
        self.publish_audio(path, None, options);
    }

    #[cfg(target_os = "macos")]
    pub(in super::super) fn available_audio_devices(&self, path: &Path) -> Arc<Vec<OutputDevice>> {
        let mut available = Arc::<Vec<OutputDevice>>::default();
        self.for_each_player(path, |player, _| {
            let devices = player.audio_devices();
            if devices.len() > available.len() {
                available = devices;
            }
        });
        available
    }

    fn publish_audio(
        &self,
        path: &Path,
        source: Option<&Rc<PlayerPreferences>>,
        options: &[LiveOption],
    ) {
        if options.is_empty() {
            return;
        }
        self.for_each_player(path, |player, _| {
            // A newer edit supersedes an unsent value for the same setting.
            player.remove_pending_audio(options);
            if source.is_some_and(|source| Rc::ptr_eq(source, player)) {
                return;
            }
            player.context.preferences().adopt_committed(|saved| {
                for option in options {
                    option.apply_to(&mut saved.audio);
                }
            });
            if let Some(form) = player.form.borrow().upgrade() {
                for option in options {
                    if let LiveOption::PreferredDevice(device) = option {
                        crate::audio_preferences::install_devices(
                            &form,
                            device,
                            &player.audio_devices(),
                        );
                    } else {
                        crate::audio_preferences::install_live_option(&form, option);
                    }
                }
            }
            player.pending_audio.borrow_mut().extend(
                options
                    .iter()
                    .filter(|option| match option {
                        // A newer profile can target a driver that only new players use.
                        LiveOption::PreferredDevice(device) => {
                            player.accepts_preferred_device(&device.name)
                        }
                        _ => true,
                    })
                    .cloned(),
            );
            player.apply_pending_audio();
        });
    }
}

impl PlayerPreferences {
    fn accepts_preferred_device(&self, name: &str) -> bool {
        let driver = if self.startup_audio_driver.applies_live() {
            self.context.preferences().snapshot().audio.driver
        } else {
            self.startup_audio_driver
        };
        driver.accepts_device(name)
    }

    fn audio_devices(&self) -> Arc<Vec<OutputDevice>> {
        self.context
            .playback()
            .lock()
            .map(|playback| playback.audio_devices.clone())
            .unwrap_or_default()
    }
}
