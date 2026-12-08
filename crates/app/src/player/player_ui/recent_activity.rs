//! Keep Open Recent and the Welcome window in sync across independent players.
mod error;
mod welcome;

use super::media_actions::recent::recent_open_menu_rows;
use crate::{
    PlayerWindow, WelcomeWindow, platform, playback_history::PlaybackHistoryState,
    playback_history_window::ApplicationHistory,
};
pub(crate) use error::RecentActivityError;
use riina_core::{
    Preferences, RecentMedia, media_reference::absolute_playback_reference, sync::lock,
};
use slint::{ComponentHandle, Model};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::{Arc, Mutex},
};

#[derive(Default)]
pub(super) struct ApplicationRecents {
    profiles: RefCell<HashMap<PathBuf, Rc<RecentActivity>>>,
}

impl ApplicationRecents {
    pub(super) fn for_profile(
        &self,
        path: &Path,
        prefs: &Preferences,
        use_system_services: bool,
    ) -> Rc<RecentActivity> {
        self.profiles
            .borrow_mut()
            .entry(path.to_path_buf())
            .or_insert_with(|| Rc::new(RecentActivity::new(path, prefs, use_system_services)))
            .clone()
    }
}

pub(super) struct RecentActivity {
    path: PathBuf,
    documents: Arc<Mutex<Vec<RecentMedia>>>,
    resume: RefCell<Vec<RecentMedia>>,
    revision: Cell<u64>,
    windows: RefCell<Vec<RecentWindow>>,
    history: OnceCell<RecentHistory>,
    use_system_services: bool,
}

struct RecentWindow {
    player: slint::Weak<PlayerWindow>,
    welcome: Option<welcome::Welcome>,
}

impl Drop for RecentWindow {
    fn drop(&mut self) {
        if let Some(welcome) = &self.welcome {
            welcome.cancel();
        }
    }
}

struct RecentHistory {
    owner: Weak<ApplicationHistory>,
    state: Arc<Mutex<PlaybackHistoryState>>,
}

impl RecentActivity {
    fn new(path: &Path, prefs: &Preferences, use_system_services: bool) -> Self {
        Self {
            path: path.to_path_buf(),
            documents: Arc::new(Mutex::new(profile_documents(prefs, use_system_services))),
            resume: RefCell::new(prefs.recent_media.clone()),
            revision: Cell::new(prefs.recent_resume_revision),
            windows: RefCell::new(Vec::new()),
            history: OnceCell::new(),
            use_system_services,
        }
    }

    pub(super) fn documents(&self) -> &Arc<Mutex<Vec<RecentMedia>>> {
        &self.documents
    }

    pub(super) fn bind_history(
        &self,
        owner: &Rc<ApplicationHistory>,
        state: &Arc<Mutex<PlaybackHistoryState>>,
    ) {
        self.history.get_or_init(|| RecentHistory {
            owner: Rc::downgrade(owner),
            state: state.clone(),
        });
    }

    pub(super) fn attach(&self, app: &PlayerWindow, welcome: Option<&WelcomeWindow>) {
        self.windows.borrow_mut().push(RecentWindow {
            player: app.as_weak(),
            welcome: welcome.map(welcome::Welcome::new),
        });
        self.refresh();
    }

    fn refresh_welcome(&self, app: &PlayerWindow, welcome: &welcome::Welcome) {
        let settings = app.player_preferences();
        if settings.get_record_recent_files() {
            let resume = settings
                .get_resume_last_position()
                .then(|| self.resume.borrow().first().cloned())
                .flatten();
            let documents = lock(&self.documents).clone();
            welcome.refresh(resume, &documents);
        } else {
            welcome.refresh(None, &[]);
        }
    }

    pub(super) fn refresh_welcome_windows(&self) {
        for (app, welcome) in self.live_windows() {
            if let Some(welcome) = welcome {
                self.refresh_welcome(&app, &welcome);
            }
        }
    }

    pub(super) fn welcome_selection(
        &self,
        app: &PlayerWindow,
        welcome: &WelcomeWindow,
        token: &str,
        resume_selected: bool,
    ) -> Option<RecentMedia> {
        let prefs = app.player_preferences();
        if !prefs.get_record_recent_files() {
            return None;
        }
        if resume_selected {
            let choice = welcome.get_recent_media().row_data(0)?;
            return (prefs.get_resume_last_position() && choice.token.as_str() == token)
                .then(|| {
                    self.resume
                        .borrow()
                        .first()
                        .filter(|entry| entry.path == token)
                        .cloned()
                })
                .flatten();
        }
        welcome
            .get_recent_documents()
            .iter()
            .any(|row| same_document(row.token.as_str(), token))
            .then(|| self.document(token))
            .flatten()
    }

    pub(super) fn document(&self, path: &str) -> Option<RecentMedia> {
        lock(&self.documents)
            .iter()
            .find(|item| same_document(&item.path, path))
            .cloned()
    }

    pub(super) fn remember_document(&self, app: &PlayerWindow, path: String, title: String) {
        if app.player_preferences().get_record_recent_files()
            && let Err(error) = self.record_documents([(path, title)])
        {
            crate::diagnostics::report(app, error.to_string());
        }
    }

    pub(super) fn record_selections(
        &self,
        paths: impl IntoIterator<Item = String>,
    ) -> Result<(), RecentActivityError> {
        self.record_documents(paths.into_iter().map(|path| {
            let local = crate::file_actions::local_media_path(&path);
            let title = local
                .as_deref()
                .and_then(Path::file_name)
                .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned());
            (path, title)
        }))
    }

    pub(super) fn record_documents(
        &self,
        documents: impl IntoIterator<Item = (String, String)>,
    ) -> Result<(), RecentActivityError> {
        let documents = documents
            .into_iter()
            .filter(|(path, _)| !path.is_empty())
            .map(|(path, title)| RecentMedia {
                path: stored_reference(path),
                title,
                position: 0.0,
            })
            .collect::<Vec<_>>();
        if documents.is_empty() {
            return Ok(());
        }
        let documents = distinct_documents(documents.iter().rev()).collect::<Vec<_>>();
        #[cfg(target_os = "macos")]
        if self.use_system_services {
            return self.record_native_documents(&documents);
        }
        if !self.save_documents(&documents)? {
            return Ok(());
        }
        let mut failure = self.sync_plugins().err().map(RecentActivityError::failed(
            "Could not update plugin recent files",
        ));
        if self.use_system_services
            && let Err(error) = platform::remember_recent_documents(
                documents.iter().rev().map(|entry| entry.path.as_str()),
            )
        {
            failure.get_or_insert_with(|| {
                RecentActivityError::failed("Could not update system recent documents")(error)
            });
        }
        failure.map_or(Ok(()), Err)
    }

    #[cfg(target_os = "macos")]
    fn record_native_documents(
        &self,
        documents: &[&RecentMedia],
    ) -> Result<(), RecentActivityError> {
        if crate::preference_load::read_valid(&self.path)
            .map_err(RecentActivityError::failed(
                "Could not read the recent files setting",
            ))?
            .is_some_and(|preferences| !preferences.record_recent_files)
        {
            return Ok(());
        }
        platform::remember_recent_documents(
            documents.iter().rev().map(|entry| entry.path.as_str()),
        )
        .map_err(RecentActivityError::failed(
            "Could not update system recent documents",
        ))?;
        self.refresh_native_documents()
    }

    #[cfg(target_os = "macos")]
    pub(super) fn refresh_native_documents(&self) -> Result<(), RecentActivityError> {
        if !self.use_system_services {
            return Ok(());
        }
        let current = platform::native_recent_documents().map_err(RecentActivityError::failed(
            "Could not read system recent documents",
        ))?;
        self.project_native_documents(&current)
    }

    #[cfg(any(target_os = "macos", test))]
    pub(super) fn project_native_documents(
        &self,
        documents: &[RecentMedia],
    ) -> Result<(), RecentActivityError> {
        let replacement: Vec<_> = distinct_documents(documents).cloned().collect();
        {
            let mut current = lock(&self.documents);
            if *current == replacement {
                return Ok(());
            }
            *current = replacement;
        }
        self.refresh();
        self.sync_plugins().map_err(RecentActivityError::failed(
            "Could not update plugin recent files",
        ))
    }

    fn save_documents(&self, documents: &[&RecentMedia]) -> Result<bool, RecentActivityError> {
        let mut updated = None;
        crate::preference_store::update_automatically(
            &self.path,
            &Preferences::default(),
            |prefs| {
                if prefs.record_recent_files {
                    let recent = &mut prefs.recent_open_documents;
                    *recent = distinct_documents(documents.iter().copied().chain(recent.iter()))
                        .take(10)
                        .cloned()
                        .collect();
                    updated = Some(recent.clone());
                }
                Ok(())
            },
        )
        .map_err(RecentActivityError::failed("Could not save Open Recent"))?;
        if let Some(updated) = updated {
            *lock(&self.documents) = updated;
            self.refresh();
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn clear_documents(&self) -> Result<(), RecentActivityError> {
        crate::preference_store::update(&self.path, &Preferences::default(), |prefs| {
            prefs.recent_open_documents.clear();
            Ok(())
        })?;
        lock(&self.documents).clear();
        self.refresh();
        let system = self.clear_system_documents();
        system.and(self.sync_plugins())
    }

    pub(super) fn clear_for_history(&self) -> Result<(), RecentActivityError> {
        let mut revision = self.revision.get();
        crate::preference_store::update(&self.path, &Preferences::default(), |prefs| {
            prefs.recent_open_documents.clear();
            prefs.recent_media.clear();
            revision = prefs.recent_resume_revision.wrapping_add(1);
            prefs.recent_resume_revision = revision;
            Ok(())
        })
        .map_err(RecentActivityError::failed("Could not clear recent files"))?;
        self.revision.set(revision);
        self.resume.borrow_mut().clear();
        lock(&self.documents).clear();
        self.refresh();
        self.clear_system_documents()
    }

    fn clear_system_documents(&self) -> Result<(), RecentActivityError> {
        if self.use_system_services {
            platform::clear_recent_documents().map_err(RecentActivityError::failed(
                "Riina’s recent files were cleared, but the system list could not be cleared",
            ))
        } else {
            Ok(())
        }
    }

    pub(super) fn revision(&self) -> u64 {
        if let Ok(Some(saved)) = crate::preference_load::read_valid(&self.path)
            && self.revision.replace(saved.recent_resume_revision) != saved.recent_resume_revision
        {
            let documents = profile_documents(&saved, self.use_system_services);
            self.resume.replace(saved.recent_media);
            *lock(&self.documents) = documents;
            self.refresh();
        }
        self.revision.get()
    }

    pub(super) fn save_resume(
        &self,
        mut media: RecentMedia,
        revision: u64,
    ) -> Result<(), RecentActivityError> {
        if self.revision.get() != revision {
            return Ok(());
        }
        media.path = stored_reference(media.path);
        let mut updated = None;
        crate::preference_store::update_automatically(
            &self.path,
            &Preferences::default(),
            |prefs| {
                if prefs.recent_resume_revision == revision && prefs.resume_last_position {
                    prefs.remember_media(media);
                    updated = Some(prefs.recent_media.clone());
                }
                Ok(())
            },
        )?;
        if let Some(updated) = updated {
            *self.resume.borrow_mut() = updated;
            self.refresh();
        }
        Ok(())
    }

    fn sync_plugins(&self) -> Result<(), RecentActivityError> {
        if let Some(history) = self.history.get()
            && let Some(owner) = history.owner.upgrade()
        {
            let entries = lock(&history.state).entries().to_vec();
            owner
                .sync_plugins(&entries)
                .map_err(RecentActivityError::History)?;
        }
        Ok(())
    }

    fn live_windows(&self) -> Vec<(PlayerWindow, Option<welcome::Welcome>)> {
        let mut registered = self.windows.borrow_mut();
        let mut windows = Vec::new();
        registered.retain(|window| {
            let Some(app) = window.player.upgrade() else {
                return false;
            };
            windows.push((app, window.welcome.clone()));
            true
        });
        windows
    }

    fn refresh(&self) {
        let rows = recent_open_menu_rows(&lock(&self.documents));
        for (app, welcome) in self.live_windows() {
            app.catalog_state()
                .set_recent_open_menu_rows(riina_ui::row_model(rows.clone()));
            app.menu_actions().invoke_video_menu_changed();
            if let Some(welcome) = welcome {
                self.refresh_welcome(&app, &welcome);
            }
        }
    }
}

fn profile_documents(preferences: &Preferences, use_system_services: bool) -> Vec<RecentMedia> {
    #[cfg(target_os = "macos")]
    if use_system_services {
        return match platform::native_recent_documents() {
            Ok(documents) => distinct_documents(&documents).cloned().collect(),
            Err(error) => {
                crate::diagnostics::warn!("Could not read system recent documents: {error}");
                Vec::new()
            }
        };
    }
    // Only macOS reads the system recent documents.
    let _ = use_system_services;
    distinct_documents(&preferences.recent_open_documents)
        .cloned()
        .collect()
}

fn stored_reference(reference: String) -> String {
    match absolute_playback_reference(&reference) {
        Ok(std::borrow::Cow::Owned(path)) => path,
        _ => reference,
    }
}

#[derive(PartialEq, Eq, Hash)]
enum DocumentKey<'a> {
    File(PathBuf),
    Reference(&'a str),
}

fn document_key(reference: &str) -> DocumentKey<'_> {
    match crate::file_actions::local_media_path(reference) {
        Some(path) => DocumentKey::File(path),
        None => DocumentKey::Reference(reference),
    }
}

pub(crate) fn same_document(left: &str, right: &str) -> bool {
    left == right || document_key(left) == document_key(right)
}

pub(crate) fn distinct_documents<'a>(
    entries: impl IntoIterator<Item = &'a RecentMedia>,
) -> impl Iterator<Item = &'a RecentMedia> {
    let mut seen = HashSet::new();
    entries
        .into_iter()
        .filter(move |entry| seen.insert(document_key(&entry.path)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_test_support::TempDir;

    #[test]
    fn windowless_document_updates_share_order_and_clear_separately_from_resume() {
        let directory = TempDir::new("windowless-recent-documents").unwrap();
        let path = directory.path().join("preferences.json");
        let resume = RecentMedia {
            path: "resume.mkv".into(),
            title: "Resume".into(),
            position: 34.0,
        };
        let prefs = Preferences {
            recent_media: vec![resume.clone()],
            ..Preferences::default()
        };
        std::fs::write(&path, serde_json::to_vec(&prefs).unwrap()).unwrap();
        let owner = ApplicationRecents::default();
        let recent = owner.for_profile(&path, &prefs, false);
        recent
            .record_documents([
                ("café.mkv".into(), "First title".into()),
                ("second.mkv".into(), "Second".into()),
                ("café.mkv".into(), "Updated title".into()),
            ])
            .unwrap();
        let player_recents = owner.for_profile(&path, &prefs, false);
        assert!(Rc::ptr_eq(&recent, &player_recents));
        let saved = crate::preference_load::read_valid(&path).unwrap().unwrap();
        assert_eq!(
            *lock(player_recents.documents()),
            saved.recent_open_documents
        );
        assert_eq!(saved.recent_open_documents.len(), 2);
        assert_eq!(saved.recent_open_documents[0].title, "Updated title");
        assert_eq!(
            saved.recent_open_documents[1].path,
            std::path::absolute("second.mkv").unwrap().to_str().unwrap()
        );

        recent.clear_documents().unwrap();
        let cleared = crate::preference_load::read_valid(&path).unwrap().unwrap();
        assert!(cleared.recent_open_documents.is_empty());
        assert!(lock(player_recents.documents()).is_empty());
        assert_eq!(cleared.recent_media, [resume]);
    }

    #[test]
    fn native_snapshot_replaces_recent_rows_without_changing_resume_or_profile() {
        let directory = TempDir::new("restored-recent-documents").unwrap();
        let path = directory.path().join("preferences.json");
        let folder = directory.path().join("Session #2%20");
        let folder_path = folder.to_str().unwrap();
        let folder_reference = url::Url::from_directory_path(&folder).unwrap().to_string();
        let original = RecentMedia {
            path: folder_path.into(),
            title: "Previous folder title".into(),
            position: 0.0,
        };
        let paused = RecentMedia {
            path: directory.path().join("paused.mkv").to_str().unwrap().into(),
            title: "Paused".into(),
            position: 34.0,
        };
        let prefs = Preferences {
            recent_open_documents: vec![original, paused.clone()],
            recent_media: vec![paused.clone()],
            ..Preferences::default()
        };
        let initial_profile = serde_json::to_vec(&prefs).unwrap();
        std::fs::write(&path, &initial_profile).unwrap();

        let activity = RecentActivity::new(&path, &prefs, false);
        let restored_folder = RecentMedia {
            path: folder_reference,
            title: "Session #2%20".into(),
            position: 0.0,
        };
        let restored_clip = RecentMedia {
            path: directory
                .path()
                .join("new clip.mkv")
                .to_str()
                .unwrap()
                .into(),
            title: "new clip.mkv".into(),
            position: 0.0,
        };
        let mut expected = vec![restored_folder, restored_clip];
        expected.extend((0..10).map(|index| RecentMedia {
            path: format!("https://example.test/clip-{index}.mp4"),
            title: format!("clip-{index}.mp4"),
            position: 0.0,
        }));
        let mut snapshot = expected.clone();
        snapshot.extend(prefs.recent_open_documents[..1].iter().cloned());
        activity.project_native_documents(&snapshot).unwrap();
        assert_eq!(*lock(activity.documents()), expected);
        assert_eq!(*activity.resume.borrow(), [paused]);

        activity.project_native_documents(&[]).unwrap();
        assert!(lock(activity.documents()).is_empty());
        assert_eq!(std::fs::read(path).unwrap(), initial_profile);
    }

    #[test]
    fn a_resume_write_requires_the_persisted_clear_revision() {
        let directory = TempDir::new("resume-revision").unwrap();
        let path = directory.path().join("preferences.json");
        let prefs = Preferences {
            resume_last_position: true,
            ..Preferences::default()
        };
        std::fs::write(&path, serde_json::to_vec(&prefs).unwrap()).unwrap();
        let older_player = RecentActivity::new(&path, &prefs, false);
        let separate_player = RecentActivity::new(&path, &prefs, false);
        separate_player.clear_for_history().unwrap();
        let media = RecentMedia {
            path: "playback.mkv".into(),
            title: "Playback".into(),
            position: 12.0,
        };
        older_player.save_resume(media.clone(), 0).unwrap();
        let after_clear = crate::preference_load::read_valid(&path).unwrap().unwrap();
        assert!(after_clear.recent_media.is_empty());

        let new_revision = older_player.revision();
        assert_eq!(new_revision, 1);
        older_player
            .save_resume(media.clone(), new_revision)
            .unwrap();
        let reopened = crate::preference_load::read_valid(&path).unwrap().unwrap();
        assert_eq!(
            reopened.recent_media,
            [RecentMedia {
                path: std::path::absolute(&media.path)
                    .unwrap()
                    .into_os_string()
                    .into_string()
                    .unwrap(),
                ..media
            }]
        );
    }

    #[test]
    fn recent_file_errors_keep_their_text() {
        let profile = TempDir::new("recent-errors").unwrap();
        // A folder where the preferences file belongs makes every write fail.
        let path = profile.path().join("preferences.json");
        std::fs::create_dir(&path).unwrap();
        let recent = RecentActivity::new(&path, &Preferences::default(), false);
        let saved = recent
            .record_documents([("/media/a.mkv".to_owned(), "a".to_owned())])
            .unwrap_err()
            .to_string();
        assert!(saved.starts_with("Could not save Open Recent: "), "{saved}");
        let cleared = recent.clear_for_history().unwrap_err().to_string();
        assert!(
            cleared.starts_with("Could not clear recent files: "),
            "{cleared}"
        );
    }
}
