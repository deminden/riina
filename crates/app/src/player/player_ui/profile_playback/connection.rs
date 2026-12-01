//! Deliver saved connection edits to the engines using that profile.

use super::{PlayerPreferences, ProfilePlayback, ProfilePlaybackBinding};
use crate::preferences::network_connection_preferences::ConnectionEdit;
use riina_core::{Command, network_preferences::LiveConnection};
use std::{path::Path, rc::Rc, time::Duration};

impl ProfilePlaybackBinding {
    pub(crate) fn publish_connection(&self, edit: &ConnectionEdit) {
        self.profile
            .publish_connection(self.player.context.preferences_path(), edit);
    }
}

impl ProfilePlayback {
    pub(in super::super) fn publish_connection(&self, path: &Path, edit: &ConnectionEdit) {
        self.for_each_player(path, |player, _| {
            player.context.preferences().adopt_committed(|saved| {
                edit.adopt(&mut saved.network);
            });
            if let Some(form) = player.form.borrow().upgrade() {
                edit.update_form(&form);
            }
            player.enqueue_connection(edit.live());
        });
    }
}

impl PlayerPreferences {
    fn enqueue_connection(self: &Rc<Self>, edit: LiveConnection) {
        if edit == LiveConnection::default() {
            return;
        }
        let mut pending = self.pending_connection.borrow_mut();
        if edit.user_agent.is_some() {
            pending.user_agent = edit.user_agent;
        }
        if edit.rtsp_transport.is_some() {
            pending.rtsp_transport = edit.rtsp_transport;
        }
        drop(pending);
        self.apply_pending_connection();
    }

    pub(super) fn apply_pending_connection(self: &Rc<Self>) {
        self.retry_connection.stop();
        let edit = self.pending_connection.borrow().clone();
        if edit == LiveConnection::default() || self.context.app().is_none() {
            return;
        }
        match self
            .context
            .commands()
            .send(Command::NetworkConnection(edit))
        {
            Ok(()) => {
                self.pending_connection.take();
            }
            Err(riina_mpv::EngineError::QueueFull) => {
                let player = Rc::downgrade(self);
                self.retry_connection.start(
                    slint::TimerMode::SingleShot,
                    Duration::from_millis(50),
                    move || {
                        if let Some(player) = player.upgrade() {
                            player.apply_pending_connection();
                        }
                    },
                );
            }
            Err(error) => {
                self.context.report(error);
                self.pending_connection.take();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player_ui::profile_playback::tests::attach;
    use riina_core::network_preferences::{Connection, RtspTransport};
    use slint::ComponentHandle;

    #[test]
    fn saved_connection_edits_reach_same_profile_engines_and_keep_independent_drafts()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let profiles = Rc::new(ProfilePlayback::default());
        let path = Path::new("network-test/preferences.json");
        let (_source, source_engine, _, source, _) = attach(&profiles, path)?;
        let (_peer, peer_engine, peer_model, peer, peer_form) = attach(&profiles, path)?;
        let (_other, other_engine, other_model, _other_binding, _other_form) =
            attach(&profiles, Path::new("other/preferences.json"))?;
        let peer_options = peer_form.global::<crate::NetworkSettingsState>();
        peer_options.set_network_http_proxy("http://draft.example".into());
        for _ in 0..8 {
            peer.player.context.commands().send(Command::ToggleMute)?;
        }

        let initial = Connection::default();
        let changed = Connection {
            user_agent: "Riina first".into(),
            rtsp_transport: RtspTransport::Udp,
            ..initial.clone()
        };
        source.publish_connection(
            &ConnectionEdit::between(&initial, &changed).ok_or("Missing edit")?,
        );
        assert_eq!(peer_model.snapshot().network, changed);
        assert_eq!(
            peer_options.get_network_http_proxy(),
            "http://draft.example"
        );
        assert_eq!(
            source_engine.commands.try_recv()?,
            Command::NetworkConnection(LiveConnection {
                user_agent: Some("Riina first".into()),
                rtsp_transport: Some(RtspTransport::Udp),
            })
        );

        let newer = Connection {
            user_agent: "Riina second".into(),
            ..changed.clone()
        };
        source
            .publish_connection(&ConnectionEdit::between(&changed, &newer).ok_or("Missing edit")?);
        let cleared = Connection {
            user_agent: String::new(),
            http_proxy: "http://committed-proxy.example".into(),
            ..newer.clone()
        };
        source
            .publish_connection(&ConnectionEdit::between(&newer, &cleared).ok_or("Missing edit")?);
        assert_eq!(source_engine.commands.try_iter().count(), 1);
        assert_eq!(peer_model.snapshot().network, cleared);
        assert_eq!(peer_options.get_network_user_agent(), "");
        assert_eq!(peer_engine.commands.try_iter().count(), 8);
        peer.player.apply_pending_connection();
        assert_eq!(
            peer_engine.commands.try_iter().collect::<Vec<_>>(),
            [Command::NetworkConnection(LiveConnection {
                user_agent: Some("Riina second".into()),
                rtsp_transport: Some(RtspTransport::Udp),
            })]
        );
        assert_eq!(other_model.snapshot().network, initial);
        assert_eq!(other_engine.commands.try_iter().count(), 0);
        Ok(())
    }
}
