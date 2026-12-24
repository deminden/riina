//! Keep plugin version checks and staged updates tied to the Settings window.
use super::{
    InstalledPlugin, PluginSettings, current_runtime_supports,
    inventory::refresh,
    status,
    updates::{apply_plugin_update, check_updates, confirm_update_permissions},
};
use crate::{PreferencesWindow, plugin_host::GlobalHandle, plugin_packages::StagedPackage};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
use riina_ui::{PluginReviewText, PluginStatus};
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

type StagedUpdate = Result<(StagedPackage, InstalledPlugin), String>;
/// The updated plugin's name, or why the update failed.
type CompletedUpdate = Result<String, String>;

pub(super) struct Requests {
    pub(super) available: Arc<Mutex<BTreeMap<String, String>>>,
    staged: Arc<Mutex<BTreeMap<u64, StagedUpdate>>>,
    completed: Arc<Mutex<BTreeMap<u64, CompletedUpdate>>>,
    next_id: Arc<AtomicU64>,
    generation: Arc<AtomicU64>,
}

impl Requests {
    pub(super) fn new() -> Self {
        Self {
            available: Arc::default(),
            staged: Arc::default(),
            completed: Arc::default(),
            next_id: Arc::new(AtomicU64::new(1)),
            generation: Arc::new(AtomicU64::new(0)),
        }
    }
}

pub(super) fn register_refresh(
    window: &PreferencesWindow,
    settings: &PluginSettings,
    requests: &Requests,
) {
    let weak = window.as_weak();
    let plugins = settings.plugins.clone();
    let entries = settings.inventory.clone();
    let enabled_plugins = settings.enabled.clone();
    let runtime_available_for_refresh = settings.runtime_available;
    let generations = requests.generation.clone();
    let available_updates_for_refresh = requests.available.clone();
    window.on_plugin_refresh(move || {
        if let Some(window) = weak.upgrade() {
            refresh(
                &window,
                &plugins,
                &entries,
                &enabled_plugins.borrow(),
                runtime_available_for_refresh,
            );
            let plugins_to_check = entries.borrow().clone();
            let generation = generations.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
            riina_core::sync::lock(&available_updates_for_refresh).clear();
            status::show(&window, PluginStatus::Checking, "");
            let weak_result = weak.clone();
            let generations_result = generations.clone();
            let available_updates_result = available_updates_for_refresh.clone();
            let started = crate::background::spawn_named("plugin-update-check", move || {
                let check = check_updates(&plugins_to_check);
                if generations_result.load(Ordering::Relaxed) != generation {
                    return;
                }
                *riina_core::sync::lock(&available_updates_result) = check.versions;
                // The result has no recipient once its window or event loop closes.
                let _ = crate::background::to_ui(weak_result, move |window| {
                    if generations_result.load(Ordering::Relaxed) == generation {
                        status::show(&window, check.status, check.names);
                    }
                });
            });
            if let Err(error) = started {
                status::show(&window, PluginStatus::CheckNotStarted, error);
            }
        }
    });
}

pub(super) fn register_staged(
    window: &PreferencesWindow,
    settings: &PluginSettings,
    requests: &Requests,
    host: Option<&GlobalHandle>,
) {
    let weak = window.as_weak();
    let staged_updates_for_stage = requests.staged.clone();
    let update_results_for_stage = requests.completed.clone();
    let enabled_for_stage = settings.enabled.clone();
    let plugins_for_stage = settings.plugins.clone();
    let preferences_for_stage = settings.preferences_path.clone();
    let plugin_host_for_stage = host.cloned();
    window.on_plugin_update_staged(move |id| {
        let Some(window) = weak.upgrade() else { return };
        let Ok(id) = u64::try_from(id) else { return };
        window.set_plugin_github_installing(false);
        let staged = riina_core::sync::lock(&staged_updates_for_stage).remove(&id);
        let Some(staged) = staged else {
            status::show(&window, PluginStatus::UpdateIncomplete, "");
            return;
        };
        let (staged, previous) = match staged {
            Ok(staged) => staged,
            Err(error) => {
                status::show(&window, PluginStatus::UpdateNotDownloaded, error);
                return;
            }
        };
        if staged.manifest.identifier != previous.manifest.identifier {
            status::show(&window, PluginStatus::WrongPackage, "");
            return;
        }
        if !confirm_update_permissions(&window, &staged.manifest, &previous.manifest) {
            status::show(&window, PluginStatus::UpdateCancelled, "");
            return;
        }
        let should_activate = enabled_for_stage
            .borrow()
            .contains(&previous.manifest.identifier)
            && plugin_host_for_stage.is_some();
        if should_activate && !current_runtime_supports(&staged.manifest) {
            status::show(&window, PluginStatus::UpdateUnsupported, "");
            return;
        }
        let plugins = plugins_for_stage.clone();
        let preferences = preferences_for_stage.clone();
        let host = plugin_host_for_stage.clone();
        let results = update_results_for_stage.clone();
        let weak_result = weak.clone();
        let id_for_result = id;
        let plugin_name = previous.manifest.name.clone();
        window.set_plugin_github_installing(true);
        let started = crate::background::spawn_named("plugin-update-apply", move || {
            let result = apply_plugin_update(
                staged,
                previous.clone(),
                &plugins,
                &preferences,
                host.as_ref(),
                should_activate,
            )
            .map(|()| previous.manifest.name);
            riina_core::sync::lock(&results).insert(id_for_result, result);
            // The result has no recipient once its window or event loop closes.
            let _ = crate::background::to_ui(weak_result, move |window| {
                window.invoke_plugin_update_completed(id_for_result as i32);
            });
        });
        if let Err(error) = started {
            window.set_plugin_github_installing(false);
            status::show(&window, PluginStatus::UpdateNotStarted, error);
        } else {
            status::show(&window, PluginStatus::Updating, plugin_name);
        }
    });
}

pub(super) fn register_completion(
    window: &PreferencesWindow,
    settings: &PluginSettings,
    requests: &Requests,
) {
    let runtime_available = settings.runtime_available;
    let weak = window.as_weak();
    let update_results = requests.completed.clone();
    let available_updates_for_completion = requests.available.clone();
    let entries = settings.inventory.clone();
    let enabled_plugins = settings.enabled.clone();
    let plugins = settings.plugins.clone();
    window.on_plugin_update_completed(move |id| {
        let Some(window) = weak.upgrade() else { return };
        window.set_plugin_github_installing(false);
        let Ok(id) = u64::try_from(id) else { return };
        let result = riina_core::sync::lock(&update_results).remove(&id);
        match result {
            Some(Ok(name)) => {
                riina_core::sync::lock(&available_updates_for_completion).clear();
                refresh(
                    &window,
                    &plugins,
                    &entries,
                    &enabled_plugins.borrow(),
                    runtime_available,
                );
                status::show(&window, PluginStatus::Updated, name);
            }
            Some(Err(error)) => window.set_plugin_update_status(error.into()),
            None => status::show(&window, PluginStatus::UpdateIncomplete, ""),
        }
    });
}

pub(super) fn register_information_update(
    window: &PreferencesWindow,
    settings: &PluginSettings,
    requests: &Requests,
) {
    let weak = window.as_weak();
    let entries = settings.inventory.clone();
    let updates = requests.available.clone();
    let staged_updates = requests.staged.clone();
    let next_id = requests.next_id.clone();
    let plugins = settings.plugins.clone();
    window.on_plugin_information_update(move || {
        let Some(window) = weak.upgrade() else { return };
        if !window.get_plugin_information_open() || window.get_plugin_information_checking()
            || window.get_plugin_github_installing()
        {
            return;
        }
        let information = window.get_plugin_information();
        let selected = entries.borrow().iter().find(|entry| {
            entry.manifest.identifier == information.identifier.as_str()
        }).cloned();
        let Some(plugin) = selected.filter(InstalledPlugin::can_update) else { return };
        let (Some(repository), Some(installed_version)) = (
            plugin.manifest.github_repo.clone(), plugin.manifest.github_version,
        ) else { return };
        let latest = riina_core::sync::lock(&updates).get(&plugin.manifest.identifier).cloned();
        let Some(latest) = latest else {
            check_selected_update(&window, updates.clone(), plugin.manifest.identifier, repository, installed_version);
            return;
        };
        let text = window.global::<PluginReviewText>();
        let response = window.window().with_winit_window(|owner| {
            MessageDialog::new()
                .set_title(text.invoke_new_version_title((&plugin.manifest.name).into()))
                .set_description(text.invoke_new_version_details(
                    (&latest).into(),
                    (&plugin.manifest.version).into(),
                ))
                .set_buttons(MessageButtons::YesNo)
                .set_parent(owner)
                .show()
        });
        if response != Some(MessageDialogResult::Yes) {
            return;
        }

        let id = next_id.fetch_add(1, Ordering::Relaxed);
        let staged = staged_updates.clone();
        let weak = window.as_weak();
        let plugins = plugins.clone();
        window.set_plugin_information_open(false);
        window.invoke_close_plugin_settings();
        window.set_plugin_github_installing(true);
        status::show(&window, PluginStatus::DownloadingUpdate, &plugin.manifest.name);
        if let Err(error) = crate::background::spawn_named("plugin-update-download", move || {
            let result = crate::plugin_github::stage_repository(&repository, &plugins)
                .map_err(String::from)
                .and_then(|staged| {
                    if staged.manifest.identifier != plugin.manifest.identifier {
                        return Err("The downloaded package identifier does not match the installed plugin.".into());
                    }
                    Ok((staged, plugin))
                });
            riina_core::sync::lock(&staged).insert(id, result);
            // Fails only after the event loop has closed, when the update has no recipient.
            let _ = crate::background::to_ui(weak, move |window| {
                window.invoke_plugin_update_staged(id as i32);
            });
        }) {
            window.set_plugin_github_installing(false);
            status::show(&window, PluginStatus::UpdateNotStarted, error);
        }
    });
}

fn check_selected_update(
    window: &PreferencesWindow,
    updates: Arc<Mutex<BTreeMap<String, String>>>,
    identifier: String,
    repository: String,
    installed_version: u64,
) {
    window.set_plugin_information_checking(true);
    window.set_plugin_information_status(status::describe(window, PluginStatus::Checking, ""));
    let owner = window.as_weak();
    if let Err(error) = crate::background::spawn_named("plugin-update-check-run", move || {
        let version = crate::plugin_github::check_new_version(&repository, installed_version);
        // Fails only after the event loop has closed, when the update has no recipient.
        let _ = crate::background::to_ui(owner, move |window| {
            window.set_plugin_information_checking(false);
            let mut information = window.get_plugin_information();
            if !window.get_plugin_information_open()
                || information.identifier.as_str() != identifier
            {
                return;
            }
            let message = match version {
                Ok(Some(version)) => {
                    riina_core::sync::lock(&updates).insert(identifier, version.clone());
                    information.update_available = version.as_str().into();
                    window.set_plugin_information(information);
                    status::describe(&window, PluginStatus::VersionAvailable, version)
                }
                Ok(None) => status::describe(&window, PluginStatus::ThisOneUpToDate, ""),
                Err(error) => error.to_string().into(),
            };
            window.set_plugin_information_status(message);
        });
    }) {
        window.set_plugin_information_checking(false);
        window.set_plugin_information_status(status::describe(
            window,
            PluginStatus::CheckNotStarted,
            error,
        ));
    }
}
