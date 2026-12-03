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

pub(crate) fn read_enabled(path: &Path) -> Result<BTreeSet<String>, String> {
    read_json(path)
}

pub(crate) fn read_grants(path: &Path) -> Result<BTreeMap<String, Vec<String>>, String> {
    read_json(path)
}

fn read_json<T: Default + DeserializeOwned>(path: &Path) -> Result<T, String> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| error.to_string()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(error.to_string()),
    }
}
