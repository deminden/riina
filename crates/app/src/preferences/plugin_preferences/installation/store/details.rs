use super::{InstallError, Store, run_worker};
use crate::{
    PreferencesWindow,
    platform::language::history_time::{HistoryTime, Style},
    plugin_github::catalog::{self, Repository},
};
use chrono::{DateTime, Local};
use riina_ui::{PluginRepositoryDetails, PluginStoreLoad, PluginStoreState};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

struct Request {
    revision: u64,
    owner: String,
    name: String,
}

#[derive(Default)]
pub(super) struct Requests {
    revision: Cell<u64>,
    timer: Timer,
    pending: RefCell<Option<Request>>,
    running: Cell<bool>,
}

impl Requests {
    pub(super) fn reset(&self) {
        self.revision.set(self.revision.get().wrapping_add(1));
        self.timer.stop();
        self.pending.take();
    }

    pub(super) fn select(
        &self,
        store: &Rc<Store>,
        state: &PluginStoreState,
        repository: Option<crate::plugin_github::GitHubRepository>,
    ) {
        self.reset();
        let Some(crate::plugin_github::GitHubRepository { owner, name }) = repository else {
            state.set_details_load(PluginStoreLoad::Idle);
            return;
        };
        state.set_details_load(PluginStoreLoad::Loading);
        let revision = self.revision.get();
        let weak = Rc::downgrade(store);
        // Holding an arrow key should reach the final selection without querying every row.
        self.timer.start(
            TimerMode::SingleShot,
            Duration::from_millis(160),
            move || {
                if let Some(store) = weak.upgrade() {
                    store.details.pending.replace(Some(Request {
                        revision,
                        owner: owner.clone(),
                        name: name.clone(),
                    }));
                    store.details.start(&store);
                }
            },
        );
    }

    fn start(&self, store: &Rc<Store>) {
        if self.running.get() {
            return;
        }
        let Some(request) = self.pending.take() else {
            return;
        };
        let Some(window) = self.current_window(store, request.revision) else {
            return;
        };
        self.running.set(true);
        let store = store.clone();
        if let Err(error) = slint::spawn_local(async move {
            store.details.receive(&store, request).await;
            store.details.running.set(false);
            store.details.start(&store);
        }) {
            self.running.set(false);
            show_error(&window, error.to_string());
        }
    }

    fn current_window(&self, store: &Store, revision: u64) -> Option<PreferencesWindow> {
        store
            .open_window()
            .filter(|_| revision == self.revision.get())
    }

    async fn receive(&self, store: &Store, request: Request) {
        let Request {
            revision,
            owner,
            name,
        } = request;
        let result = run_worker("plugin-repository-details", move || {
            catalog::repository(&owner, &name).map_err(InstallError::from)
        })
        .await;
        let Some(window) = self.current_window(store, revision) else {
            return;
        };
        let repository = match result {
            Ok(repository) => repository,
            Err(error) => {
                show_error(&window, error.to_string());
                return;
            }
        };
        let avatar = repository.avatar_url();
        let state = window.global::<PluginStoreState>();
        state.set_details(project(repository));
        state.set_details_load(PluginStoreLoad::Loaded);
        drop(window);

        let Some(url) = avatar else { return };
        let pixels = run_worker("plugin-repository-avatar", move || {
            Ok(catalog::avatar(&url))
        })
        .await;
        if let Ok(Some(pixels)) = pixels
            && let Some(window) = self.current_window(store, revision)
        {
            let state = window.global::<PluginStoreState>();
            let mut details = state.get_details();
            let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                pixels.as_raw(),
                pixels.width(),
                pixels.height(),
            );
            details.avatar = Image::from_rgba8(buffer);
            state.set_details(details);
        }
    }
}

fn show_error(window: &PreferencesWindow, error: String) {
    let state = window.global::<PluginStoreState>();
    state.set_details_error(error.into());
    state.set_details_load(PluginStoreLoad::Failed);
}

fn project(repository: Repository) -> PluginRepositoryDetails {
    let updated = repository
        .pushed_at
        .as_deref()
        .unwrap_or(&repository.updated_at);
    let updated = DateTime::parse_from_rfc3339(updated)
        .ok()
        .map(|date| HistoryTime::current().format(&date.with_timezone(&Local), Style::DayHeading));
    PluginRepositoryDetails {
        name: repository.full_name.into(),
        description: repository.description.unwrap_or_default().into(),
        stars: repository.stargazers_count.to_string().into(),
        forks: repository.forks_count.to_string().into(),
        issues: repository.open_issues_count.to_string().into(),
        language: repository.language.unwrap_or_default().into(),
        updated: updated.unwrap_or_default().into(),
        avatar: Image::default(),
    }
}
