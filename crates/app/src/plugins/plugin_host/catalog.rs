//! Package discovery and saved preferences shared by the player and application hosts.
use super::PluginHostError;

use crate::plugins::plugin_state;
use riina_core::plugin::Manifest;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) struct InstalledPlugin {
    pub(super) manifest: Arc<Manifest>,
    pub(super) directory: PathBuf,
}

pub(super) fn enabled_packages(directory: &Path, enabled_path: &Path) -> Vec<InstalledPlugin> {
    let locale = crate::platform::language::current_locale_identifier();
    let enabled = plugin_state::read_enabled(enabled_path).unwrap_or_default();
    let mut plugins = crate::plugin_packages::discover(directory, locale.as_deref())
        .plugins
        .into_iter()
        .filter(|plugin| enabled.contains(&plugin.manifest.identifier))
        .map(|plugin| InstalledPlugin {
            manifest: Arc::new(plugin.manifest),
            directory: plugin.directory,
        })
        .collect::<Vec<_>>();
    let installed = plugins
        .iter()
        .map(|plugin| plugin.manifest.identifier.clone())
        .collect::<Vec<_>>();
    let order = read_plugin_order(enabled_path);
    let order = riina_core::plugin_order::normalize(&order, &installed);
    let positions = order
        .iter()
        .enumerate()
        .map(|(position, identifier)| (identifier.as_str(), position))
        .collect::<BTreeMap<_, _>>();
    plugins.sort_by_key(|plugin| {
        positions
            .get(plugin.manifest.identifier.as_str())
            .copied()
            .unwrap_or(usize::MAX)
    });
    plugins
}

pub(super) fn read_plugin_order(enabled_path: &Path) -> Vec<String> {
    plugin_state::load_order(&enabled_path.with_file_name("plugin-order.json"))
}

pub(super) fn load_grants(path: &Path, identifier: &str) -> Result<Vec<String>, PluginHostError> {
    let mut grants = plugin_state::read_grants(path)?;
    Ok(grants.remove(identifier).unwrap_or_default())
}
