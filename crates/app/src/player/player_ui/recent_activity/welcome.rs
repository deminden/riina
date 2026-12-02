//! Check resume availability and file aliases without delaying the Welcome window.
use super::super::media_actions::recent::present_welcome_history;
use super::same_document;
use crate::{WelcomeWindow, background, file_actions::local_media_path};
use riina_core::{RecentMedia, sync::lock};
use slint::ComponentHandle;
use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};

#[derive(Clone)]
pub(super) struct Welcome {
    view: slint::Weak<WelcomeWindow>,
    state: Arc<Mutex<State>>,
}

#[derive(Clone, PartialEq, Eq)]
struct Paths {
    resume: String,
    documents: Vec<String>,
}

#[derive(Default)]
struct Input {
    resume: Option<RecentMedia>,
    documents: Vec<RecentMedia>,
    paths: Option<Paths>,
}

impl Input {
    fn new(resume: Option<RecentMedia>, documents: &[RecentMedia]) -> Self {
        let resume = resume.filter(|entry| local_media_path(&entry.path).is_some());
        let paths = resume.as_ref().map(|entry| Paths {
            resume: entry.path.clone(),
            documents: documents
                .iter()
                .filter(|item| !same_document(&item.path, &entry.path))
                .map(|item| item.path.clone())
                .collect(),
        });
        Self {
            resume,
            documents: documents.to_vec(),
            paths,
        }
    }
}

struct Checked {
    paths: Paths,
    available: bool,
    aliases: HashSet<String>,
    complete: bool,
}

#[derive(Default)]
struct State {
    input: Input,
    checked: Option<Checked>,
    running: bool,
}

impl State {
    fn unchecked(&self) -> Option<&Paths> {
        self.input.paths.as_ref().filter(|paths| {
            self.checked
                .as_ref()
                .is_none_or(|checked| checked.paths != **paths || !checked.complete)
        })
    }

    fn projection(&self) -> Projection {
        let cached = self.checked.as_ref().filter(|checked| {
            self.input
                .paths
                .as_ref()
                .is_some_and(|paths| paths.resume == checked.paths.resume)
        });
        let resume = cached
            .filter(|checked| checked.available)
            .and(self.input.resume.as_ref());
        let documents = self
            .input
            .documents
            .iter()
            .filter(|entry| {
                resume.is_none_or(|resume| {
                    !same_document(&resume.path, &entry.path)
                        && cached.is_none_or(|checked| !checked.aliases.contains(&entry.path))
                })
            })
            .cloned()
            .collect();
        Projection {
            resume: resume.cloned(),
            documents,
            pending_resume: self.input.paths.is_some() && cached.is_none() && self.running,
        }
    }
}

struct Projection {
    resume: Option<RecentMedia>,
    documents: Vec<RecentMedia>,
    pending_resume: bool,
}

impl Projection {
    fn show(&self, welcome: &WelcomeWindow) {
        present_welcome_history(
            welcome,
            self.resume.as_ref(),
            &self.documents,
            self.pending_resume,
        );
    }
}

impl Welcome {
    pub(super) fn new(view: &WelcomeWindow) -> Self {
        Self {
            view: view.as_weak(),
            state: Arc::default(),
        }
    }

    pub(super) fn refresh(&self, resume: Option<RecentMedia>, documents: &[RecentMedia]) {
        let start = {
            let mut state = lock(&self.state);
            state.input = Input::new(resume, documents);
            if state.input.paths.is_none() {
                state.checked = None;
            }
            let start = !state.running && state.unchecked().is_some();
            state.running |= start;
            start
        };
        if start {
            let worker = self.clone();
            if let Err(error) = background::spawn_named("riina-welcome-file-checks", move || {
                worker.run();
            }) {
                lock(&self.state).running = false;
                crate::diagnostics::warn!("Could not check recent files: {error}");
            }
        }
        if let Some(view) = self.view.upgrade() {
            projection(&self.state).show(&view);
        }
    }

    pub(super) fn cancel(&self) {
        let mut state = lock(&self.state);
        state.input = Input::default();
        state.checked = None;
    }

    fn run(&self) {
        loop {
            let paths = {
                let mut state = lock(&self.state);
                let Some(paths) = state.unchecked().cloned() else {
                    state.running = false;
                    return;
                };
                paths
            };
            let file = local_media_path(&paths.resume).filter(|path| path.is_file());
            let Some(file) = file else {
                self.publish(&paths, false, Some(HashSet::new()));
                continue;
            };
            if !self.publish(&paths, true, None) {
                continue;
            }
            // The resume row is already available if a subsequent alias lookup is slow.
            let aliases = file.canonicalize().map_or_else(
                |_| HashSet::new(),
                |resolved| {
                    paths
                        .documents
                        .iter()
                        .take_while(|_| lock(&self.state).input.paths.as_ref() == Some(&paths))
                        .filter(|entry| {
                            local_media_path(entry).is_some_and(|path| {
                                path.canonicalize().is_ok_and(|path| path == resolved)
                            })
                        })
                        .cloned()
                        .collect()
                },
            );
            self.publish(&paths, true, Some(aliases));
        }
    }

    fn publish(&self, paths: &Paths, available: bool, aliases: Option<HashSet<String>>) -> bool {
        {
            let mut state = lock(&self.state);
            if state.input.paths.as_ref() != Some(paths) {
                return false;
            }
            let complete = aliases.is_some();
            let aliases = aliases.unwrap_or_else(|| {
                state
                    .checked
                    .take()
                    .filter(|checked| checked.paths.resume == paths.resume && available)
                    .map_or_else(HashSet::new, |checked| checked.aliases)
            });
            state.checked = Some(Checked {
                paths: paths.clone(),
                available,
                aliases,
                complete,
            });
        }
        let state = self.state.clone();
        let _ = background::to_ui(self.view.clone(), move |welcome| {
            projection(&state).show(&welcome);
        });
        true
    }
}

fn projection(state: &Mutex<State>) -> Projection {
    lock(state).projection()
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_test_support::TempDir;
    use std::{fs, path::Path};

    fn recent(path: &Path) -> RecentMedia {
        RecentMedia {
            path: path.to_string_lossy().into_owned(),
            title: "Test media".into(),
            position: 12.0,
        }
    }

    #[test]
    fn resume_aliases_are_removed_only_after_the_file_check() {
        let directory = TempDir::new("welcome-file-check").unwrap();
        let root = directory.path();
        let nested = root.join("nested");
        fs::create_dir(&nested).unwrap();
        let file = root.join("resume.mkv");
        fs::write(&file, b"fixture").unwrap();
        let resume = recent(&file);
        let other = recent(&root.join("different.mkv"));
        let documents = [
            other.clone(),
            resume.clone(),
            recent(&nested.join("..").join("resume.mkv")),
        ];
        let state = Arc::new(Mutex::new(State {
            input: Input::new(Some(resume.clone()), &documents),
            running: true,
            ..State::default()
        }));
        let pending = projection(&state);
        assert!(pending.resume.is_none());
        assert!(pending.pending_resume);
        assert_eq!(pending.documents, documents);

        let welcome = Welcome {
            view: slint::Weak::default(),
            state: state.clone(),
        };
        welcome.run();
        let resolved = projection(&state);
        assert_eq!(resolved.resume, Some(resume.clone()));
        assert_eq!(resolved.documents, [other]);
        assert!(!resolved.pending_resume);

        fs::remove_file(file).unwrap();
        welcome.cancel();
        lock(&state).input = Input::new(Some(resume), &documents);
        welcome.run();
        let missing = projection(&state);
        assert!(missing.resume.is_none());
        assert_eq!(missing.documents, documents);
    }

    #[test]
    fn a_result_for_retired_preferences_cannot_restore_recent_rows() {
        let entry = recent(Path::new("resume.mkv"));
        let state = Arc::new(Mutex::new(State {
            input: Input::new(Some(entry.clone()), &[entry]),
            running: true,
            ..State::default()
        }));
        let paths = lock(&state).input.paths.clone().unwrap();
        let welcome = Welcome {
            view: slint::Weak::default(),
            state: state.clone(),
        };
        welcome.cancel();
        assert!(!welcome.publish(&paths, true, Some(HashSet::new())));
        let current = projection(&state);
        assert!(current.resume.is_none());
        assert!(current.documents.is_empty());
        assert!(!current.pending_resume);
    }
}
