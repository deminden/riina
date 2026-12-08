//! Automatic searches wait for local subtitle discovery and a current credential.
use super::{SearchRequests, source};
use crate::repeating_timer::RepeatingTimer;
use crate::{
    PlaybackStore, PlayerWindow, online_subtitles_credentials::Credential,
    subtitle_discovery::Readiness,
};
use riina_core::{
    Phase, Playback, TrackKind,
    online_subtitles::{Preferences, Provider},
    subtitle_controls::AutoLoadMode,
};
use slint::{ComponentHandle, TimerMode};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

const SETTLE_TIME: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, PartialEq, Eq)]
struct Candidate {
    generation: u64,
    provider: Provider,
}

#[derive(Default)]
struct AutomaticSearch {
    settling: Option<(Candidate, Instant)>,
    searched: Option<u64>,
    credential_check: Option<(Candidate, mpsc::Receiver<bool>)>,
    checked: Option<Candidate>,
}

impl AutomaticSearch {
    fn settled(&mut self, candidate: Candidate, now: Instant) -> bool {
        match self.settling {
            Some((current, since)) if current == candidate => {
                now.duration_since(since) >= SETTLE_TIME
            }
            _ => {
                self.settling = Some((candidate, now));
                false
            }
        }
    }

    fn credential_ready(&mut self, candidate: Candidate, missing: Option<Credential>) -> bool {
        if self.completed_check(candidate) || missing.is_none() {
            return true;
        }
        if self.credential_check.is_none()
            && self.checked != Some(candidate)
            && let Some(credential) = missing
        {
            self.checked = Some(candidate);
            let (sender, receiver) = mpsc::sync_channel(1);
            let started = crate::background::spawn_named("riina-subtitle-credential", move || {
                let ready = credential
                    .resolve(String::new())
                    .is_ok_and(|secret| !secret.trim().is_empty());
                // The requester may have stopped waiting; the reply then has no recipient.
                let _ = sender.send(ready);
            });
            if started.is_ok() {
                self.credential_check = Some((candidate, receiver));
            }
        }
        false
    }

    fn completed_check(&mut self, candidate: Candidate) -> bool {
        let Some((checked, receiver)) = self.credential_check.take() else {
            return false;
        };
        match receiver.try_recv() {
            Ok(ready) => checked == candidate && ready,
            Err(mpsc::TryRecvError::Disconnected) => false,
            Err(mpsc::TryRecvError::Empty) => {
                self.credential_check = Some((checked, receiver));
                false
            }
        }
    }

    fn decide(
        &mut self,
        app: &PlayerWindow,
        playback: &Playback,
        readiness: &Readiness,
        requests: &SearchRequests,
    ) -> bool {
        let Ok(settings) = crate::online_subtitles_preferences::current_player(app) else {
            return false;
        };
        let Ok(auto_load) = crate::subtitle_auto_load_preferences::current_player(app) else {
            return false;
        };
        let generation = playback.generation;
        if !eligible(playback, &settings)
            || self.searched == Some(generation)
            || requests.manual.get() == Some(generation)
        {
            self.settling = None;
            return false;
        }
        if playback
            .tracks
            .iter()
            .any(|track| track.kind == TrackKind::Sub)
        {
            self.searched = Some(generation);
            return false;
        }
        if auto_load.mode != AutoLoadMode::Disabled && !readiness.is_ready(generation) {
            self.settling = None;
            return false;
        }
        let candidate = Candidate {
            generation,
            provider: settings.provider,
        };
        if !self.settled(candidate, Instant::now()) {
            return false;
        }
        let plugin_available = settings.plugin_provider.as_deref().is_some_and(|key| {
            crate::online_subtitles_preferences::plugin_label(app, key).is_some()
        });
        let missing = if plugin_available {
            None
        } else {
            missing_credential(&settings)
        };
        if !self.credential_ready(candidate, missing) {
            return false;
        }
        self.settling = None;
        self.searched = Some(generation);
        true
    }
}

fn eligible(playback: &Playback, settings: &Preferences) -> bool {
    settings.auto_search
        && matches!(playback.phase, Phase::Playing | Phase::Paused)
        && playback.duration.unwrap_or_default()
            >= f64::from(settings.auto_search_threshold_minutes) * 60.0
        && source::has_local_media(playback)
}

fn missing_credential(settings: &Preferences) -> Option<Credential> {
    match settings.provider {
        Provider::OpenSubtitles if settings.api_key.trim().is_empty() => {
            Some(Credential::OpenSubtitles)
        }
        Provider::Assrt if settings.assrt_token.trim().is_empty() => Some(Credential::Assrt),
        _ => None,
    }
}

pub(super) fn install_automatic_search(
    app: &PlayerWindow,
    playback: PlaybackStore,
    subtitle_discovery_ready: Arc<Readiness>,
    requests: Rc<SearchRequests>,
) -> Rc<RepeatingTimer> {
    let search = Rc::new(RefCell::new(AutomaticSearch::default()));
    let search_for_tick = search.clone();
    let weak_app = app.as_weak();
    let timer = Rc::new(RepeatingTimer::default());
    timer.start(TimerMode::Repeated, SETTLE_TIME, move || {
        let Some(app) = weak_app.upgrade() else {
            return;
        };
        let state = riina_core::sync::lock(&playback).clone();
        let should_start =
            search_for_tick
                .borrow_mut()
                .decide(&app, &state, &subtitle_discovery_ready, &requests);
        if should_start {
            requests.automatic.set(Some(state.generation));
            app.menu_actions().invoke_find_online_subtitles();
        }
    });
    if !app.get_loaded() || !app.player_preferences().get_open_subtitles_auto_search() {
        timer.stop();
    }
    let weak_timer = Rc::downgrade(&timer);
    app.on_open_subtitles_auto_search_changed(move |enabled| {
        let Some(timer) = weak_timer.upgrade() else {
            return;
        };
        if enabled {
            if !timer.running() {
                timer.restart();
            }
        } else {
            timer.stop();
            search.borrow_mut().settling = None;
        }
    });
    timer
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_core::PlaylistEntry;

    #[test]
    fn automatic_search_excludes_streams_even_with_a_plugin_provider() {
        let settings = Preferences {
            auto_search: true,
            auto_search_threshold_minutes: 2,
            plugin_provider: Some("plugin:org.example.fixture:subtitles".into()),
            ..Preferences::default()
        };
        let entry = |id, filename: &str, current| PlaylistEntry {
            id,
            filename: filename.to_owned(),
            title: None,
            current,
            playing: false,
        };
        let local =
            url::Url::from_file_path(std::env::temp_dir().join("local-fixture.mkv")).unwrap();
        let mut playback = Playback {
            phase: Phase::Paused,
            duration: Some(120.0),
            active_playlist_entry: Some(2),
            playlist: vec![
                entry(1, local.as_str(), true),
                entry(2, "https://example.test/stream.mkv", false),
            ]
            .into(),
            ..Playback::default()
        };
        assert!(!eligible(&playback, &settings));
        playback.active_playlist_entry = Some(1);
        assert!(eligible(&playback, &settings));
        playback.duration = Some(119.0);
        assert!(!eligible(&playback, &settings));
    }

    #[test]
    fn a_credential_result_cannot_start_a_search_for_a_replacement_file_or_provider() {
        let original = Candidate {
            generation: 1,
            provider: Provider::OpenSubtitles,
        };
        let changed = [
            Candidate {
                generation: 2,
                ..original
            },
            Candidate {
                provider: Provider::Assrt,
                ..original
            },
        ];
        let now = Instant::now();
        let mut search = AutomaticSearch::default();
        assert!(!search.settled(original, now));
        assert!(search.settled(original, now + SETTLE_TIME));
        for candidate in changed {
            let (sender, receiver) = mpsc::sync_channel(1);
            search.credential_check = Some((original, receiver));
            assert!(!search.completed_check(candidate));
            sender.send(true).unwrap();
            assert!(!search.completed_check(candidate));
            assert!(search.credential_check.is_none());
            assert!(!search.settled(candidate, now + SETTLE_TIME));
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        search.credential_check = Some((original, receiver));
        sender.send(true).unwrap();
        assert!(search.completed_check(original));
    }
}
