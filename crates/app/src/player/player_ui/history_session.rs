//! History recording and synchronization for one player session.
use super::{observation_dispatch::HistoryObservation, recent_activity::RecentActivity};
use crate::{
    PlaybackStore, PlayerWindow,
    platform::language::TrackLabels,
    playback_history::{self, HistoryClearError, PlaybackHistoryState},
    playback_history_store, playback_history_window,
    plugin_host::PluginHostHandle,
};
use riina_core::{Preferences, RecentMedia, playback_history::Entry};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) struct LoadedHistory {
    path: PathBuf,
    entries: Vec<Entry>,
    write_path: Option<PathBuf>,
}

impl LoadedHistory {
    pub(super) fn load(app: &PlayerWindow, prefs_path: &Path) -> Self {
        let path = playback_history_store::path_for_preferences(prefs_path);
        let mut write_path = Some(path.clone());
        let entries = match playback_history_store::load(&path) {
            Ok(entries) => entries,
            Err(error) => {
                crate::diagnostics::warn!("Could not load playback history: {error}");
                if let Some((kept, entries)) = playback_history_store::set_aside(&path, &error) {
                    let name = kept.file_name().unwrap_or_default().to_string_lossy();
                    crate::diagnostics::report(
                        app,
                        format!(
                            "Playback history was damaged and starts again. \
                             The original file was kept as {name}."
                        ),
                    );
                    entries
                } else {
                    crate::diagnostics::report(
                        app,
                        format!("Could not load playback history: {error}"),
                    );
                    write_path = None;
                    Vec::new()
                }
            }
        };
        Self {
            path,
            entries,
            write_path,
        }
    }

    pub(super) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(super) fn start_tracking(
        self,
        prefs_path: &Path,
        prefs: &Preferences,
        recent_documents: RecentDocuments,
        track_labels: TrackLabels,
    ) -> Tracking {
        let session_id = playback_history::next_history_session_id();
        let watch_later_directory = prefs_path.with_file_name("watch-later");
        let state = playback_history::shared_playback_history_state(
            self.path,
            self.entries,
            self.write_path,
            Some(watch_later_directory.clone()),
        );
        Tracking {
            state,
            recording: Arc::new(AtomicBool::new(prefs.record_playback_history)),
            recent_documents,
            session_id,
            watch_later_directory,
            track_labels,
        }
    }
}

type RecentDocuments = Arc<Mutex<Vec<RecentMedia>>>;

pub(super) struct Tracking {
    pub(super) state: Arc<Mutex<PlaybackHistoryState>>,
    pub(super) recording: Arc<AtomicBool>,
    recent_documents: RecentDocuments,
    session_id: u64,
    watch_later_directory: PathBuf,
    track_labels: TrackLabels,
}

impl Tracking {
    pub(super) fn observe(&self, plugin: Option<PluginHostHandle>) -> HistoryObservation {
        HistoryObservation {
            recent_documents: self.recent_documents.clone(),
            history: self.state.clone(),
            record_history: self.recording.clone(),
            session_id: self.session_id,
            plugin,
            plugin_lists: Default::default(),
            last_plugin_context: Default::default(),
            watch_later_directory: self.watch_later_directory.clone(),
            watch_later_revision: Default::default(),
            track_labels: self.track_labels.clone(),
        }
    }

    pub(super) fn install_recording_action(&self, app: &PlayerWindow) {
        let record_history = self.recording.clone();
        app.on_record_playback_history_changed(move |enabled| {
            record_history.store(enabled, Ordering::Release);
        });
    }

    pub(super) fn window_context(
        &self,
        prefs_path: &Path,
        plugin: Option<PluginHostHandle>,
        latest_playback: PlaybackStore,
    ) -> (
        playback_history_window::Archive,
        playback_history_window::HistorySync,
    ) {
        let recent_documents = self.recent_documents.clone();
        let track_labels = self.track_labels.clone();
        let sync = Arc::new(move |history: &[Entry]| {
            sync_plugin(
                plugin.as_ref(),
                &latest_playback,
                &recent_documents,
                history,
                &track_labels,
            )
        });
        (
            playback_history_window::Archive {
                history: self.state.clone(),
                preferences_path: prefs_path.to_path_buf(),
            },
            sync,
        )
    }

    pub(super) fn clear_hook(
        &self,
        path: PathBuf,
        recent: Rc<RecentActivity>,
        history_window: Rc<playback_history_window::ApplicationHistory>,
    ) -> impl Fn() -> Result<usize, HistoryClearError> + Clone + 'static {
        let playback_history = self.state.clone();
        move || {
            let mut history = playback_history
                .lock()
                .map_err(|_| HistoryClearError::Unavailable)?;
            let removed = history.clear(&path).map_err(HistoryClearError::Clear)?;
            let entries = history.entries().to_vec();
            drop(history);
            let cleared = recent.clear_for_history().map_err(String::from);
            let synced = history_window.sync_plugins(&entries).map_err(String::from);
            cleared.and(synced).map_err(HistoryClearError::Follow)?;
            Ok(removed)
        }
    }
}

fn sync_plugin(
    plugin: Option<&PluginHostHandle>,
    latest_playback: &PlaybackStore,
    recent_documents: &RecentDocuments,
    history: &[Entry],
    track_labels: &TrackLabels,
) -> Result<(), playback_history_window::PluginSyncError> {
    let Some(plugin) = plugin else {
        return Ok(());
    };
    let playback = latest_playback
        .lock()
        .map_err(|_| playback_history_window::PluginSyncError::PlaybackUnavailable)?
        .clone();
    let context = crate::plugin_snapshot::player_file_context(
        &playback,
        &recent_documents
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        history,
        track_labels,
    );
    plugin
        .update_player_file_context(context)
        .map_err(playback_history_window::PluginSyncError::Host)
}
