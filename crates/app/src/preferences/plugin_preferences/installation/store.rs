//! Keep catalog and repository requests tied to their open sheet and selection.
mod details;

use super::{InstallError, Installer, PluginSettings, Source, run_worker};
use crate::{
    PreferencesWindow, platform,
    plugin_github::{
        self,
        catalog::{self, Entry},
    },
};
use riina_ui::{PluginStoreEntry, PluginStoreLoad, PluginStoreState};
use slint::{ComponentHandle, ModelRc, StandardListViewItem, Weak};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Copy)]
struct Selection {
    official: bool,
    index: usize,
}

pub(super) struct Store {
    window: Weak<PreferencesWindow>,
    settings: PluginSettings,
    official: Vec<Entry>,
    community: RefCell<Vec<Entry>>,
    selection: Cell<Option<Selection>>,
    loading_community: Cell<bool>,
    details: details::Requests,
}

impl Store {
    pub(super) fn new(window: &PreferencesWindow, settings: &PluginSettings) -> Rc<Self> {
        Rc::new(Self {
            window: window.as_weak(),
            settings: settings.clone(),
            official: catalog::official(),
            community: RefCell::default(),
            selection: Cell::new(None),
            loading_community: Cell::new(false),
            details: details::Requests::default(),
        })
    }

    pub(super) fn connect(self: &Rc<Self>, window: &PreferencesWindow, installer: &Rc<Installer>) {
        let state = window.global::<PluginStoreState>();
        let this = self.clone();
        window.on_plugin_request_github_install(move || this.open());
        let weak = self.window.clone();
        state.on_repository_edited(move |source| {
            if let Some(window) = weak.upgrade() {
                window.global::<PluginStoreState>().set_repository_valid(
                    plugin_github::standardize_repository(source.as_str()).is_ok(),
                );
            }
        });
        let this = self.clone();
        state.on_selected(move |official, index| {
            if let Ok(index) = usize::try_from(index) {
                this.select(Selection { official, index });
            }
        });
        let this = self.clone();
        state.on_visit_website(move || {
            if let Some(window) = this.open_window()
                && let Some(entry) = this.selected()
                && let Err(error) = platform::open_http_url_in_browser(&entry.website)
            {
                window
                    .global::<PluginStoreState>()
                    .set_status(error.to_string().into());
            }
        });
        let this = self.clone();
        let installer = installer.clone();
        state.on_install_selection(move || {
            if this.open_window().is_some()
                && let Some(entry) = this.selected()
                && entry.repository().is_some()
                && !this.is_installed(&entry)
            {
                installer.start(Source::Repository {
                    source: entry.website,
                    expected_identifier: Some(entry.identifier),
                });
            }
        });
        let this = self.clone();
        state.on_retry_community(move || this.load_community());
    }

    fn open_window(&self) -> Option<PreferencesWindow> {
        self.window
            .upgrade()
            .filter(PreferencesWindow::get_plugin_github_sheet_open)
    }

    fn open(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if window.get_plugin_github_installing() || window.get_plugin_github_sheet_open() {
            return;
        }
        self.details.reset();
        self.selection.set(None);
        self.community.borrow_mut().clear();
        let state = window.global::<PluginStoreState>();
        state.set_repository("".into());
        state.set_repository_valid(false);
        state.set_community_load(PluginStoreLoad::Idle);
        state.set_details_load(PluginStoreLoad::Idle);
        state.set_status("".into());
        self.refresh_installed(&window);
        window.set_plugin_github_sheet_open(true);
        self.load_community();
    }

    fn load_community(self: &Rc<Self>) {
        let Some(window) = self.open_window() else {
            return;
        };
        let state = window.global::<PluginStoreState>();
        state.set_community_load(PluginStoreLoad::Loading);
        // A request already in flight is still the same public catalog when the sheet reopens.
        if self.loading_community.replace(true) {
            return;
        }
        let this = self.clone();
        if let Err(error) = slint::spawn_local(async move {
            let result = run_worker("plugin-community-catalog", || {
                catalog::community().map_err(InstallError::from)
            })
            .await;
            this.loading_community.set(false);
            let Some(window) = this.open_window() else {
                return;
            };
            let state = window.global::<PluginStoreState>();
            match result {
                Ok(entries) => {
                    *this.community.borrow_mut() = entries;
                    state.set_community(this.rows(&this.community.borrow()));
                    state.set_community_load(PluginStoreLoad::Loaded);
                }
                Err(error) => set_community_error(&state, error.to_string()),
            }
        }) {
            self.loading_community.set(false);
            set_community_error(&state, error.to_string());
        }
    }

    fn selected(&self) -> Option<Entry> {
        let selection = self.selection.get()?;
        if selection.official {
            self.official.get(selection.index).cloned()
        } else {
            self.community.borrow().get(selection.index).cloned()
        }
    }

    fn select(self: &Rc<Self>, selection: Selection) {
        let Some(window) = self.open_window() else {
            return;
        };
        self.selection.set(Some(selection));
        let entry = self.selected();
        let state = window.global::<PluginStoreState>();
        state.set_entry(self.project(entry.as_ref()));
        self.details
            .select(self, &state, entry.and_then(|entry| entry.repository()));
    }

    pub(super) fn refresh_installed(&self, window: &PreferencesWindow) {
        let state = window.global::<PluginStoreState>();
        state.set_official(self.rows(&self.official));
        state.set_community(self.rows(&self.community.borrow()));
        state.set_entry(self.project(self.selected().as_ref()));
    }

    fn is_installed(&self, entry: &Entry) -> bool {
        self.settings
            .inventory
            .borrow()
            .iter()
            .any(|plugin| plugin.manifest.identifier == entry.identifier)
    }

    fn rows(&self, entries: &[Entry]) -> ModelRc<StandardListViewItem> {
        riina_ui::row_model(
            entries
                .iter()
                .map(|entry| {
                    let label = if self.is_installed(entry) {
                        format!("✓ {}", entry.name)
                    } else {
                        entry.name.clone()
                    };
                    StandardListViewItem::from(slint::SharedString::from(label))
                })
                .collect::<Vec<_>>(),
        )
    }

    fn project(&self, entry: Option<&Entry>) -> PluginStoreEntry {
        entry.map_or_else(PluginStoreEntry::default, |entry| PluginStoreEntry {
            name: entry.name.as_str().into(),
            identifier: entry.identifier.as_str().into(),
            description: entry.description.as_str().into(),
            website: entry.website.as_str().into(),
            installable: entry.repository().is_some(),
            installed: self.is_installed(entry),
        })
    }
}

fn set_community_error(state: &PluginStoreState, error: String) {
    state.set_community_error(error.into());
    state.set_community_load(PluginStoreLoad::Failed);
}
