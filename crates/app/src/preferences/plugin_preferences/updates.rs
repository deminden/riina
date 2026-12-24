//! Downloaded plugin replacement retains rollback and permission recovery.
use super::{InstalledPlugin, permissions::*};
use crate::PreferencesWindow;
use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
use riina_core::plugin::Manifest;
use riina_ui::PluginStatus;
use slint::ComponentHandle;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(super) struct UpdateCheck {
    pub(super) status: PluginStatus,
    /// The plugins the status is about.
    pub(super) names: String,
    /// New versions by plugin identifier.
    pub(super) versions: BTreeMap<String, String>,
}

pub(super) fn check_updates(plugins: &[InstalledPlugin]) -> UpdateCheck {
    let mut updates = Vec::new();
    let mut versions = BTreeMap::new();
    let mut failures = Vec::new();
    let mut checked = 0;
    for plugin in plugins.iter().filter(|plugin| plugin.can_update()) {
        let manifest = &plugin.manifest;
        let (Some(repository), Some(version)) = (&manifest.github_repo, manifest.github_version)
        else {
            continue;
        };
        checked += 1;
        match crate::plugin_github::check_new_version(repository, version) {
            Ok(Some(current)) => {
                updates.push(format!("{} {current}", manifest.name));
                versions.insert(manifest.identifier.clone(), current);
            }
            Ok(None) => {}
            Err(error) => {
                crate::diagnostics::warn!("Could not check {} for updates: {error}", manifest.name);
                failures.push(manifest.name.clone());
            }
        }
    }
    let (status, names) = match (updates.is_empty(), failures.is_empty()) {
        _ if checked == 0 => (PluginStatus::NothingToCheck, Vec::new()),
        (true, true) => (PluginStatus::UpToDate, Vec::new()),
        (true, false) => (PluginStatus::ChecksFailed, failures),
        (false, true) => (PluginStatus::UpdatesAvailable, updates),
        (false, false) => (PluginStatus::UpdatesAvailableSomeFailed, updates),
    };
    UpdateCheck {
        status,
        names: names.join(", "),
        versions,
    }
}

pub(super) fn confirm_update_permissions(
    window: &PreferencesWindow,
    updated: &Manifest,
    previous: &Manifest,
) -> bool {
    let previous_permissions = previous
        .known_permissions()
        .map(|permission| permission_name(permission).to_owned())
        .collect::<BTreeSet<_>>();
    let requested = updated
        .permissions
        .iter()
        .filter(|permission| !previous_permissions.contains(*permission))
        .map(|permission| format!("• {}", permission_caption(window, permission)))
        .collect::<Vec<_>>();
    if requested.is_empty() {
        return true;
    }
    let text = window.global::<riina_ui::PluginReviewText>();
    MessageDialog::new()
        .set_title(
            text.invoke_update_title(updated.name.as_str().into())
                .as_str(),
        )
        .set_description(
            text.invoke_update_details(requested.join("\n").into())
                .as_str(),
        )
        .set_buttons(MessageButtons::YesNo)
        .show()
        == MessageDialogResult::Yes
}

pub(super) fn apply_plugin_update(
    staged: crate::plugin_packages::StagedPackage,
    previous: InstalledPlugin,
    plugins_directory: &Path,
    preferences_path: &Path,
    host: Option<&crate::plugin_host::GlobalHandle>,
    should_activate: bool,
) -> Result<(), String> {
    if !previous.can_update() {
        return Err("This plugin package is managed outside Riina's updater.".into());
    }
    let identifier = previous.manifest.identifier.clone();
    if staged.manifest.identifier != identifier {
        return Err(
            "The downloaded package identifier does not match the installed plugin.".into(),
        );
    }
    let plan = staged.reserve(plugins_directory, Some(&previous))?;
    let old_grants = read_plugin_grants(preferences_path, &identifier)?;
    if should_activate {
        let Some(host) = host else {
            return Err("The plugin host is unavailable for an active plugin update.".into());
        };
        if let Err(error) = host.suspend_for_update(identifier.clone()) {
            if let Err(restart_error) =
                host.activate_after_update(previous.manifest.clone(), previous.directory.clone())
            {
                crate::diagnostics::warn!(
                    "Could not resume the previous plugin after suspension failed: {restart_error}"
                );
            }
            return Err(error.into());
        }
    }
    let updated_manifest = plan.manifest().clone();
    let mut replacement = match plan.place() {
        Ok(replacement) => replacement,
        Err(error) => {
            let mut recovery = Vec::new();
            if should_activate
                && let Some(host) = host
                && Manifest::load_from_directory(&previous.directory).is_ok_and(|manifest| {
                    manifest.identifier == previous.declared_identifier
                        && manifest.version == previous.manifest.version
                })
                && let Err(restart_error) = host
                    .activate_after_update(previous.manifest.clone(), previous.directory.clone())
            {
                recovery.push(format!("previous plugin restart failed: {restart_error}"));
            }
            return Err(append_recovery(error.into(), recovery));
        }
    };
    let mut activating = false;
    let applied = (|| {
        save_updated_permissions(
            preferences_path,
            &updated_manifest,
            &previous.manifest,
            old_grants.as_deref().unwrap_or_default(),
        )?;
        if should_activate && let Some(host) = host {
            activating = true;
            host.activate_after_update(updated_manifest, replacement.directory().to_owned())?;
        }
        Ok::<(), String>(())
    })();
    if let Err(error) = applied {
        let mut recovery = Vec::new();
        if activating
            && let Some(host) = host
            && let Err(suspend_error) = host.suspend_for_update(identifier.clone())
        {
            recovery.push(format!("updated plugin suspension failed: {suspend_error}"));
        }
        if let Err(rollback_error) = replacement.rollback() {
            recovery.push(format!("package rollback failed: {rollback_error}"));
        }
        if let Err(restore_error) =
            restore_plugin_grants(preferences_path, &identifier, old_grants.as_deref())
        {
            recovery.push(format!("permission restore failed: {restore_error}"));
        }
        if recovery.is_empty()
            && should_activate
            && let Some(host) = host
            && let Err(restart_error) =
                host.activate_after_update(previous.manifest, previous.directory)
        {
            recovery.push(format!("previous plugin restart failed: {restart_error}"));
        }
        return Err(append_recovery(
            format!("Could not apply the plugin update: {error}"),
            recovery,
        ));
    }
    if let Err(error) = replacement.commit() {
        crate::diagnostics::warn!("Could not finish cleaning up the plugin update: {error}");
    }
    Ok(())
}

pub(super) fn append_recovery(message: String, recovery: Vec<String>) -> String {
    if recovery.is_empty() {
        message
    } else {
        format!("{message}; recovery problems: {}", recovery.join("; "))
    }
}
