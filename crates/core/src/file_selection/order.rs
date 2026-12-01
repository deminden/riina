//! Order local selections without changing the references sent to playback.
use std::{
    cmp::Ordering,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};
use url::Url;

pub(super) fn sort(paths: &mut Vec<String>, compare_names: &impl Fn(&str, &str) -> Ordering) {
    if paths.len() < 2 {
        return;
    }
    let mut parents = HashMap::<PathBuf, Rc<str>>::new();
    let mut entries: Vec<_> = paths
        .drain(..)
        .map(|path| {
            let parent = Path::new(&path)
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            let key = if let Some(key) = parents.get(parent) {
                Rc::clone(key)
            } else {
                let key: Rc<str> = directory_key(parent).into();
                parents.insert(parent.to_path_buf(), Rc::clone(&key));
                key
            };
            (key, path)
        })
        .collect();
    entries.sort_unstable_by(|(left_parent, left), (right_parent, right)| {
        left_parent.cmp(right_parent).then_with(|| {
            let left_name = Path::new(left)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            let right_name = Path::new(right)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            compare_names(&left_name, &right_name).then_with(|| left.cmp(right))
        })
    });
    paths.extend(entries.into_iter().map(|(_, path)| path));
}

fn directory_key(parent: &Path) -> String {
    // The pinned selector compares the escaped parent URL, including its
    // directory slash. Lexical resolution keeps aliases and links intact.
    std::path::absolute(parent)
        .ok()
        .and_then(|absolute| Url::from_directory_path(absolute).ok())
        .map_or_else(|| parent.to_string_lossy().into_owned(), String::from)
}
