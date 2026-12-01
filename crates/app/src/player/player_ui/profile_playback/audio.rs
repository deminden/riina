//! Publish committed audio preferences and retry writes to a busy player.

use super::{PlayerPreferences, ProfilePlayback, ProfilePlaybackBinding};
use riina_core::{Command, audio_preferences::LiveOption};
use std::{path::Path, rc::Rc, time::Duration};

impl PlayerPreferences {
    fn remove_pending_audio(&self, edits: &[LiveOption]) {
        let mut pending = self.pending_audio.borrow_mut();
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
}

impl ProfilePlayback {
    #[cfg(target_os = "macos")]
    pub(in super::super) fn adopt_application_audio(&self, path: &Path, options: &[LiveOption]) {
        self.publish_audio(path, None, options);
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
                    crate::audio_preferences::install_live_option(&form, option);
                }
            }
            player.pending_audio.borrow_mut().extend_from_slice(options);
            player.apply_pending_audio();
        });
    }
}
