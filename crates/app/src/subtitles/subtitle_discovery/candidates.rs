//! Find local media and subtitle candidates within the search limits.
use std::{
    collections::HashSet,
    ffi::OsStr,
    path::{Path, PathBuf},
};

const MAX_SEARCH_DIRECTORIES: usize = 128;
const MAX_ENTRIES_PER_DIRECTORY: usize = 4096;
const MAX_CANDIDATE_SUBTITLES: usize = 8192;
const MEDIA_EXTENSIONS: &[&str] = &[
    "3g2", "3gp", "3gp2", "3gpp", "aac", "ac3", "a52", "aif", "aiff", "ape", "asf", "avi", "dff",
    "divx", "dv", "dsf", "f4a", "f4b", "f4p", "f4v", "flac", "flv", "m1v", "m2a", "m2p", "m2ts",
    "m2v", "m4a", "m4v", "mka", "mkv", "mov", "moov", "mp1", "mp2", "mp3", "mp4", "mpa", "mpeg",
    "mpeg1", "mpeg2", "mpeg4", "mpg", "mpg3", "mpv", "mts", "mt2s", "oga", "ogg", "opus", "ps",
    "qt", "ram", "rm", "rmvb", "ts", "wav", "webm", "wma", "wmv", "wv", "wtv", "xm",
];

pub(super) fn read_subtitle_candidates(
    media_path: &Path,
    search_paths: &str,
    is_current: impl Fn() -> bool,
) -> Vec<(PathBuf, String)> {
    let directories = expand_search_paths(media_path, search_paths);
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    for directory in directories.into_iter().take_while(|_| is_current()) {
        for path in visible_regular_files(&directory).filter(|path| is_subtitle_path(path)) {
            let Some(stem) = path.file_stem().and_then(OsStr::to_str) else {
                continue;
            };
            if seen.insert(path.clone()) {
                let stem = stem.to_lowercase();
                candidates.push((path, stem));
                if candidates.len() >= MAX_CANDIDATE_SUBTITLES {
                    break;
                }
            }
        }
        if candidates.len() >= MAX_CANDIDATE_SUBTITLES {
            break;
        }
    }
    candidates
}

fn expand_search_paths(media_path: &Path, configured: &str) -> Vec<PathBuf> {
    let media_directory = media_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut directories = vec![media_directory.to_path_buf()];
    let mut seen = HashSet::from([media_directory.to_path_buf()]);
    for configured_path in
        std::env::split_paths(configured).filter(|path| !path.as_os_str().is_empty())
    {
        if directories.len() >= MAX_SEARCH_DIRECTORIES {
            break;
        }
        let Some(path) = expand_home(configured_path) else {
            continue;
        };
        let wildcard = path.file_name() == Some(OsStr::new("*"));
        if path
            .components()
            .any(|component| component.as_os_str().to_string_lossy().contains(['*', '?']))
            && !wildcard
        {
            continue;
        }
        let base = if wildcard {
            path.parent().unwrap_or_else(|| Path::new("."))
        } else {
            &path
        };
        let base = if base.is_absolute() {
            base.to_path_buf()
        } else {
            media_directory.join(base)
        };
        if wildcard {
            let Ok(entries) = std::fs::read_dir(base) else {
                continue;
            };
            let mut children = entries
                .take(MAX_ENTRIES_PER_DIRECTORY)
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name();
                    if name.to_string_lossy().starts_with('.') {
                        return None;
                    }
                    let kind = entry.file_type().ok()?;
                    (kind.is_dir() && !kind.is_symlink()).then_some(entry.path())
                })
                .collect::<Vec<_>>();
            children.sort();
            for child in children {
                if directories.len() >= MAX_SEARCH_DIRECTORIES {
                    break;
                }
                if seen.insert(child.clone()) {
                    directories.push(child);
                }
            }
        } else if base.is_dir() && seen.insert(base.clone()) {
            directories.push(base);
        }
    }
    directories
}

fn expand_home(path: PathBuf) -> Option<PathBuf> {
    let text = path.to_str()?;
    let Some(rest) = text.strip_prefix('~') else {
        return Some(path);
    };
    if !rest.is_empty() && !rest.starts_with(['/', '\\']) {
        return Some(path);
    }
    let home = dirs::home_dir()?;
    Some(if rest.is_empty() {
        home
    } else {
        home.join(rest.trim_start_matches(['/', '\\']))
    })
}

fn is_subtitle_path(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| {
            riina_core::file_selection::SUPPORTED_SUBTITLE_EXTENSIONS
                .contains(&extension.to_lowercase().as_str())
        })
}

pub(super) fn sibling_media_files(media_path: &Path) -> Vec<PathBuf> {
    media_path
        .parent()
        .into_iter()
        .flat_map(visible_regular_files)
        .filter(|path| is_media_path(path))
        .collect()
}

fn visible_regular_files(directory: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .take(MAX_ENTRIES_PER_DIRECTORY)
        .flatten()
        .filter_map(|entry| {
            if entry.file_name().to_string_lossy().starts_with('.') {
                return None;
            }
            let kind = entry.file_type().ok()?;
            (kind.is_file() && !kind.is_symlink()).then(|| entry.path())
        })
}

fn is_media_path(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| {
            let extension = extension.to_ascii_lowercase();
            MEDIA_EXTENSIONS.contains(&extension.as_str())
                || riina_core::file_selection::SUPPORTED_VIDEO_EXTENSIONS
                    .contains(&extension.as_str())
                || riina_core::file_selection::SUPPORTED_AUDIO_EXTENSIONS
                    .contains(&extension.as_str())
        })
}
