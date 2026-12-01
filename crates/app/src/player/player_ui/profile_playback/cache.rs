//! Deliver committed cache choices to every other player using the same profile.
use super::{PlayerPreferences, ProfilePlayback, ProfilePlaybackBinding};
use crate::preferences::network_cache_edit::CacheEdit;
use riina_core::{
    Command,
    network_preferences::{Cache, LiveCache},
};
use std::{path::Path, rc::Rc, time::Duration};

impl ProfilePlaybackBinding {
    pub(crate) fn publish_cache(&self, edit: &CacheEdit) {
        self.profile.publish_cache(
            self.player.context.preferences_path(),
            Some(&self.player),
            edit,
        );
    }
}

impl ProfilePlayback {
    #[cfg(target_os = "macos")]
    pub(in super::super) fn publish_application_cache(&self, path: &Path, edit: &CacheEdit) {
        self.publish_cache(path, None, edit);
    }

    fn publish_cache(&self, path: &Path, origin: Option<&Rc<PlayerPreferences>>, edit: &CacheEdit) {
        let options = edit.engine();
        self.for_each_player(path, |player, app| {
            if origin.is_some_and(|origin| Rc::ptr_eq(origin, player)) {
                let pending = player.pending_cache.get().unsent(options);
                player.pending_cache.set(pending);
                if pending == LiveCache::default() {
                    player.retry_cache.stop();
                }
                return;
            }

            let model = player.context.preferences();
            model.adopt_committed(|saved| edit.adopt(&mut saved.network_cache));
            if let Some(form) = player.form.borrow().upgrade() {
                edit.update_form(&form);
            }
            model.write_player::<Cache>(app);
            if options != LiveCache::default() {
                let mut pending = player.pending_cache.get();
                pending.append(options);
                player.pending_cache.set(pending);
                player.apply_pending_cache();
            }
        });
    }
}

impl PlayerPreferences {
    fn apply_pending_cache(self: &Rc<Self>) {
        self.retry_cache.stop();
        let options = self.pending_cache.get();
        if options == LiveCache::default() || self.context.app().is_none() {
            return;
        }
        match self.context.commands().send(Command::NetworkCache(options)) {
            Ok(()) => {
                self.pending_cache.take();
            }
            Err(riina_mpv::EngineError::QueueFull) => {
                let player = Rc::downgrade(self);
                self.retry_cache.start(
                    slint::TimerMode::SingleShot,
                    Duration::from_millis(50),
                    move || {
                        if let Some(player) = player.upgrade() {
                            player.apply_pending_cache();
                        }
                    },
                );
            }
            Err(error) => {
                self.context.report(error);
                self.pending_cache.take();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NetworkSettingsState, player_ui::profile_playback::tests::attach};
    use riina_ui::PlayerPreferences as PlayerForm;
    use slint::ComponentHandle;

    #[test]
    fn saved_cache_edits_reach_same_profile_peers_and_coalesce_when_they_are_busy()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let directory = riina_test_support::TempDir::new("profile-network-cache")?;
        let path = directory.path().join("shared.json");
        let profiles = Rc::new(ProfilePlayback::default());
        let (_source, source_engine, _, source, _) = attach(&profiles, &path)?;
        let (peer_app, peer_engine, peer_model, peer, peer_window) = attach(&profiles, &path)?;
        let (_other, other_engine, other_model, _other_binding, _other_window) =
            attach(&profiles, &directory.path().join("other.json"))?;

        let form = peer_window.global::<NetworkSettingsState>();
        form.set_network_cache_pause_wait_text("2.75".into());
        for _ in 0..8 {
            peer.player.context.commands().send(Command::ToggleMute)?;
        }

        let initial = Cache::default();
        let first = Cache {
            prefetch_secs: 72_000,
            show_seeking_throbber: false,
            ..initial.clone()
        };
        source.publish_cache(&CacheEdit::between(&initial, &first).ok_or("Missing cache edit")?);
        assert_eq!(peer_model.snapshot().network_cache, first);
        assert_eq!(form.get_network_cache_prefetch_secs_text(), "72000");
        assert_eq!(form.get_network_cache_pause_wait_text(), "2.75");
        assert!(
            !peer_app
                .global::<PlayerForm>()
                .get_network_show_seeking_throbber()
        );

        let second = Cache {
            buffer_size_kib: 192_000,
            ..first.clone()
        };
        source
            .publish_cache(&CacheEdit::between(&first, &second).ok_or("Missing newer cache edit")?);
        assert_eq!(peer_engine.commands.try_iter().count(), 8);
        peer.player.apply_pending_cache();
        assert_eq!(
            peer_engine.commands.try_iter().collect::<Vec<_>>(),
            [Command::NetworkCache(LiveCache::between(&initial, &second))],
        );

        let indicators = Cache {
            show_buffering_throbber: false,
            ..second.clone()
        };
        source.publish_cache(
            &CacheEdit::between(&second, &indicators).ok_or("Missing indicator edit")?,
        );
        assert_eq!(peer_model.snapshot().network_cache, indicators);
        assert!(!form.get_network_show_buffering_throbber());
        assert_eq!(peer_engine.commands.try_iter().count(), 0);
        assert_eq!(source_engine.commands.try_iter().count(), 0);
        assert_eq!(other_engine.commands.try_iter().count(), 0);
        assert_eq!(other_model.snapshot().network_cache, initial);

        for _ in 0..8 {
            peer.player.context.commands().send(Command::ToggleMute)?;
        }
        let pending = Cache {
            pause_wait_secs: 2.5,
            buffer_size_kib: 193_000,
            ..indicators.clone()
        };
        source.publish_cache(
            &CacheEdit::between(&indicators, &pending).ok_or("Missing blocked edit")?,
        );
        assert_eq!(peer_engine.commands.try_iter().count(), 8);
        let local = Cache {
            pause_wait_secs: 3.5,
            ..pending.clone()
        };
        let local_edit = CacheEdit::between(&pending, &local).ok_or("Missing local edit")?;
        peer.player
            .context
            .commands()
            .send(Command::NetworkCache(local_edit.engine()))?;
        peer.publish_cache(&local_edit);
        peer.player.apply_pending_cache();
        assert_eq!(
            peer_engine.commands.try_iter().collect::<Vec<_>>(),
            [
                Command::NetworkCache(local_edit.engine()),
                Command::NetworkCache(LiveCache {
                    buffer_size_kib: Some(193_000),
                    ..LiveCache::default()
                }),
            ],
        );
        Ok(())
    }
}
