//! Reads the plugin preferences shared by Settings and the runtime hosts.

use serde::de::DeserializeOwned;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
};

pub(crate) fn load_order(path: &Path) -> Vec<String> {
    read_json(path).unwrap_or_default()
}

/// A plugin state file could not be read; shown as the reader reported it.
#[derive(Debug)]
pub(crate) enum PluginStateError {
    Io(io::Error),
    Json(serde_json::Error),
}

impl std::fmt::Display for PluginStateError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::Json(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for PluginStateError {}

impl From<io::Error> for PluginStateError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for PluginStateError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// Temporary bridge for the untyped Settings plugin code.
impl From<PluginStateError> for String {
    fn from(error: PluginStateError) -> Self {
        error.to_string()
    }
}

pub(crate) fn read_enabled(path: &Path) -> Result<BTreeSet<String>, PluginStateError> {
    read_json(path)
}

pub(crate) fn read_grants(path: &Path) -> Result<BTreeMap<String, Vec<String>>, PluginStateError> {
    read_json(path)
}

fn read_json<T: Default + DeserializeOwned>(path: &Path) -> Result<T, PluginStateError> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(PluginStateError::Json),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(PluginStateError::Io(error)),
    }
}
