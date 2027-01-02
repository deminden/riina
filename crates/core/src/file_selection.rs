//! Local-file selection rules from the pinned PlayerCore/DraggingDetect workflow.
mod order;

use crate::media_reference::NetworkUrlError;
use std::{
    cmp::Ordering,
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

// Utility.blacklistExt also excludes multi-file playlists from directory scans.
const MULTI_FILE_PLAYLIST_EXTENSIONS: &[&str] = &["m3u", "m3u8", "pls"];
pub const SUPPORTED_SUBTITLE_EXTENSIONS: &[&str] = &[
    "utf", "utf8", "utf-8", "idx", "sub", "srt", "smi", "rt", "ssa", "aqt", "jss", "js", "ass",
    "mks", "vtt", "sup", "scc", "lrc",
];

// IINA's supportedFileExt sets drive folder scans and same-folder playlist adds.
pub const SUPPORTED_VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "avi", "m4v", "mov", "3gp", "ts", "mts", "m2ts", "wmv", "flv", "f4v", "asf",
    "webm", "rm", "rmvb", "qt", "dv", "mpg", "mpeg", "mxf", "vob", "gif", "ogv", "ogm",
];
pub const SUPPORTED_AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "aac", "mka", "dts", "flac", "ogg", "oga", "mogg", "m4a", "ac3", "opus", "wav", "wv",
    "aiff", "aif", "ape", "tta", "tak",
];

#[derive(Debug)]
pub enum SelectionError {
    InvalidPath,
    InvalidUnicode,
    Cancelled,
    Url(NetworkUrlError),
    ScanFolder(std::io::Error),
    ReadEntry(std::io::Error),
}

impl std::fmt::Display for SelectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidPath => f.write_str("The media path is empty or contains a NUL byte"),
            Self::InvalidUnicode => f.write_str("The path contains invalid Unicode"),
            Self::Cancelled => f.write_str("Media selection was cancelled"),
            Self::Url(error) => error.fmt(f),
            Self::ScanFolder(error) => write!(f, "Cannot scan folder: {error}"),
            Self::ReadEntry(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for SelectionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Url(error) => Some(error),
            Self::ScanFolder(error) | Self::ReadEntry(error) => Some(error),
            Self::InvalidPath | Self::InvalidUnicode | Self::Cancelled => None,
        }
    }
}

pub fn prepare(
    paths: Vec<String>,
    open_media: bool,
    compare_names: impl Fn(&str, &str) -> Ordering,
) -> Result<Vec<String>, SelectionError> {
    prepare_cancellable(paths, open_media, compare_names, || false)
}

pub fn prepare_cancellable(
    paths: Vec<String>,
    open_media: bool,
    compare_names: impl Fn(&str, &str) -> Ordering,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<String>, SelectionError> {
    check_cancelled(&cancelled)?;
    if paths
        .iter()
        .any(|path| path.is_empty() || path.contains('\0'))
    {
        return Err(SelectionError::InvalidPath);
    }
    if open_media && paths.len() == 1 && crate::media_reference::is_network_url_candidate(&paths[0])
    {
        return Ok(vec![
            crate::media_reference::validate_network_url(&paths[0])
                .map_err(SelectionError::Url)?
                .to_owned(),
        ]);
    }
    // PlayerCore.openURLs lets mpv expand a single playlist before applying the
    // regular blacklist. Playlist additions deliberately use the regular rules.
    if open_media
        && paths.len() == 1
        && (is_bluray_folder(Path::new(&paths[0])) || is_playlist_file(&paths[0]))
    {
        return Ok(paths);
    }
    let mut files = Vec::new();
    let mut local_files = Vec::new();
    let mut seen = HashSet::new();
    for path in paths {
        check_cancelled(&cancelled)?;
        if crate::media_reference::is_network_url_candidate(&path) {
            // URLs are already explicit playlist entries; never treat their
            // slashes as directories or reorder them with local selections.
            flush_local_files(&mut local_files, &mut files, &mut seen, &compare_names);
            let url = crate::media_reference::validate_network_url(&path)
                .map_err(SelectionError::Url)?
                .to_owned();
            if seen.insert(url.clone()) {
                files.push(url);
            }
            continue;
        }
        if Path::new(&path).is_dir() {
            scan_folder(Path::new(&path), &cancelled, |media| {
                local_files.push(media);
                false
            })?;
        } else if accepts_playlist_file(&path) {
            local_files.push(path);
        }
    }
    check_cancelled(&cancelled)?;
    flush_local_files(&mut local_files, &mut files, &mut seen, &compare_names);
    check_cancelled(&cancelled)?;
    Ok(files)
}

fn check_cancelled(cancelled: impl Fn() -> bool) -> Result<(), SelectionError> {
    if cancelled() {
        Err(SelectionError::Cancelled)
    } else {
        Ok(())
    }
}

/// Check a hovered path without collecting or sorting an entire directory.
pub fn can_add_to_playlist(path: &str, cancelled: impl Fn() -> bool) -> bool {
    if path.is_empty() || path.contains('\0') || cancelled() {
        return false;
    }
    if crate::media_reference::is_network_url_candidate(path) {
        crate::media_reference::validate_network_url(path).is_ok()
    } else if Path::new(path).is_dir() {
        scan_folder(Path::new(path), cancelled, |_| true).unwrap_or(false)
    } else {
        accepts_playlist_file(path)
    }
}

fn accepts_playlist_file(path: &str) -> bool {
    let extension = extension(path);
    !SUPPORTED_SUBTITLE_EXTENSIONS.contains(&extension.as_str())
        && !MULTI_FILE_PLAYLIST_EXTENSIONS.contains(&extension.as_str())
}

/// Recognize the subtitle formats accepted by IINA's file-drop fallback.
pub fn is_supported_subtitle(path: &str) -> bool {
    !Path::new(path).is_dir() && SUPPORTED_SUBTITLE_EXTENSIONS.contains(&extension(path).as_str())
}

pub fn is_supported_media(path: &str) -> bool {
    has_media_extension(Path::new(path))
}

fn has_media_extension(path: &Path) -> bool {
    let extension = extension(path);
    SUPPORTED_VIDEO_EXTENSIONS.contains(&extension.as_str())
        || SUPPORTED_AUDIO_EXTENSIONS.contains(&extension.as_str())
}

pub fn is_supported_video(path: &str) -> bool {
    SUPPORTED_VIDEO_EXTENSIONS.contains(&extension(path).as_str())
}

pub fn is_playlist_file(path: &str) -> bool {
    let extension = extension(path);
    extension == "cue" || MULTI_FILE_PLAYLIST_EXTENSIONS.contains(&extension.as_str())
}

fn flush_local_files(
    local_files: &mut Vec<String>,
    files: &mut Vec<String>,
    seen: &mut HashSet<String>,
    compare_names: &impl Fn(&str, &str) -> Ordering,
) {
    order::sort(local_files, compare_names);
    files.extend(
        local_files
            .drain(..)
            .filter(|path| seen.insert(path.clone())),
    );
}

fn is_bluray_folder(path: &Path) -> bool {
    [path.to_path_buf(), path.join("BDMV")]
        .iter()
        .any(|folder| {
            folder.join("MovieObject.bdmv").is_file() && folder.join("index.bdmv").is_file()
        })
}

fn scan_folder(
    root: &Path,
    cancelled: impl Fn() -> bool,
    mut accept: impl FnMut(String) -> bool,
) -> Result<bool, SelectionError> {
    // Walk real directories only. A link to a file keeps its visible name.
    let mut pending = vec![(root.to_path_buf(), true)];
    while let Some((folder, is_root)) = pending.pop() {
        if cancelled() {
            return Ok(false);
        }
        let entries = fs::read_dir(&folder).map_err(SelectionError::ScanFolder)?;
        for entry in entries {
            if cancelled() {
                return Ok(false);
            }
            let entry = entry.map_err(SelectionError::ReadEntry)?;
            if is_root && entry.file_name().to_string_lossy().starts_with('.') {
                // The compatibility rule checks the root-relative prefix, rather
                // than every component: visible/.nested/video.mkv remains eligible.
                continue;
            }
            let path = entry.path();
            let kind = entry.file_type().map_err(SelectionError::ReadEntry)?;
            if kind.is_dir() {
                pending.push((path, false));
            } else if let Some(media) = media_file(path, kind)?
                && accept(media)
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn media_file(path: PathBuf, kind: fs::FileType) -> Result<Option<String>, SelectionError> {
    // Check the suffix before decoding the full path or following a link.
    if !has_media_extension(&path) || !(kind.is_file() || kind.is_symlink() && path.is_file()) {
        return Ok(None);
    }
    path.into_os_string()
        .into_string()
        .map(Some)
        .map_err(|_| SelectionError::InvalidUnicode)
}

fn extension(path: impl AsRef<Path>) -> String {
    path.as_ref()
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::SelectionError;
    fn prepare(paths: Vec<String>, open_media: bool) -> Result<Vec<String>, SelectionError> {
        // Synthetic ordering verifies comparator injection without pretending that
        // a portable test reproduces a native locale's filename collation.
        super::prepare(paths, open_media, |left, right| {
            left.len().cmp(&right.len()).then_with(|| left.cmp(right))
        })
    }

    struct TestTree {
        _directory: riina_test_support::TempDir,
        root: std::path::PathBuf,
    }

    impl TestTree {
        fn new() -> Self {
            let directory = riina_test_support::TempDir::new("file-selection").unwrap();
            let root = directory.path().canonicalize().unwrap();
            Self {
                _directory: directory,
                root,
            }
        }

        fn path(&self, name: &str) -> String {
            self.root.join(name).into_os_string().into_string().unwrap()
        }

        fn file(&self, name: &str) {
            let path = self.root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, []).unwrap();
        }
    }

    #[test]
    fn folder_discovery_filters_unknowns_and_root_hidden_entries_without_duplicates() {
        let tree = TestTree::new();
        for name in [
            "clip10.MKV",
            "clip2.mkv",
            "caption.srt",
            "custom.format",
            ".hidden/video.mkv",
            "visible/.nested/音楽.wav",
            "visible/deep/movie.mp4",
        ] {
            tree.file(name);
        }
        let files = prepare(vec![tree.path(""), tree.path("clip2.mkv")], true).unwrap();
        assert_eq!(
            files,
            [
                tree.path("clip2.mkv"),
                tree.path("clip10.MKV"),
                tree.path("visible/.nested/音楽.wav"),
                tree.path("visible/deep/movie.mp4")
            ]
        );
        // Unknown extensions are eligible only when explicitly selected.
        assert_eq!(
            prepare(vec![tree.path("custom.format")], true).unwrap(),
            [tree.path("custom.format")]
        );
    }

    #[test]
    fn grouped_folders_use_encoded_parent_order_and_native_filename_order() {
        let tree = TestTree::new();
        for name in [
            "Alpha/clip.mkv",
            "École 清/clip10.mkv",
            "École 清/clip2.mkv",
            "Set #2/clip.mkv",
            "Set/clip.mkv",
        ] {
            tree.file(name);
        }

        let selection = ["Set", "Alpha", "École 清/clip2.mkv", "Set #2", "École 清"];
        let expected = [
            "École 清/clip2.mkv",
            "École 清/clip10.mkv",
            "Alpha/clip.mkv",
            "Set #2/clip.mkv",
            "Set/clip.mkv",
        ]
        .map(|name| tree.path(name));
        for open in [true, false] {
            let paths = selection.iter().map(|name| tree.path(name)).collect();
            assert_eq!(prepare(paths, open).unwrap(), expected);
        }

        let url = "https://example.test/stream?token=a%2Fb";
        assert_eq!(
            prepare(
                vec![tree.path("Alpha"), url.into(), tree.path("École 清")],
                true
            )
            .unwrap(),
            [
                tree.path("Alpha/clip.mkv"),
                url.into(),
                tree.path("École 清/clip2.mkv"),
                tree.path("École 清/clip10.mkv"),
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn linked_media_is_discovered_by_its_visible_name_without_scanning_linked_folders() {
        use std::os::unix::fs::symlink;

        let tree = TestTree::new();
        tree.file("target/real.avi");
        std::fs::create_dir(tree.path("selection")).unwrap();
        symlink(
            tree.path("target/real.avi"),
            tree.path("selection/clip10.mkv"),
        )
        .unwrap();
        symlink(
            tree.path("target/real.avi"),
            tree.path("selection/clip2.mkv"),
        )
        .unwrap();
        symlink(tree.path("target"), tree.path("selection/other-folder")).unwrap();

        let folder = tree.path("selection");
        assert!(super::can_add_to_playlist(&folder, || false));
        for open in [true, false] {
            assert_eq!(
                prepare(vec![folder.clone()], open).unwrap(),
                [
                    tree.path("selection/clip2.mkv"),
                    tree.path("selection/clip10.mkv")
                ]
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn links_to_folders_or_missing_files_cannot_make_a_folder_playable() {
        use std::os::unix::fs::symlink;

        let tree = TestTree::new();
        tree.file("target/real.mkv");
        let folder = tree.path("selection");
        std::fs::create_dir(&folder).unwrap();
        symlink(tree.path("target"), tree.path("selection/folder.mp4")).unwrap();
        symlink(tree.path("missing"), tree.path("selection/gone.mp3")).unwrap();

        assert!(!super::can_add_to_playlist(&folder, || false));
        for open in [true, false] {
            assert!(prepare(vec![folder.clone()], open).unwrap().is_empty());
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_media_paths_need_to_be_representable_as_text() {
        use std::os::unix::ffi::OsStrExt;

        let tree = TestTree::new();
        tree.file("file");
        let kind = std::fs::metadata(tree.path("file")).unwrap().file_type();
        let media = |bytes: &[u8]| {
            let path = tree.root.join(std::ffi::OsStr::from_bytes(bytes));
            super::media_file(path, kind)
        };
        assert!(media(b"notes-\xff.txt").unwrap().is_none());
        assert!(matches!(
            media(b"track-\xff.flac"),
            Err(super::SelectionError::InvalidUnicode)
        ));
    }

    #[test]
    fn a_cancelled_recursive_scan_never_returns_a_partial_selection() {
        let tree = TestTree::new();
        for index in 0..18 {
            tree.file(&format!("folder{index}/clip.mkv"));
        }
        let checks = std::cell::Cell::new(0);
        let result = super::prepare_cancellable(vec![tree.path("")], true, str::cmp, || {
            checks.set(checks.get() + 1);
            checks.get() >= 12
        });
        assert!(matches!(result, Err(SelectionError::Cancelled)));
    }

    #[test]
    fn playlist_hover_uses_the_same_file_and_folder_rules_as_insertion() {
        use super::can_add_to_playlist;

        let tree = TestTree::new();
        tree.file("empty/captions.srt");
        tree.file("empty/.hidden/clip.mkv");
        tree.file("mixed/visible/.nested/clip.mkv");
        for (name, accepted) in [
            ("empty", false),
            ("mixed", true),
            ("empty/captions.srt", false),
            ("folder.m3u8", false),
            ("recording.unusual", true),
        ] {
            assert_eq!(can_add_to_playlist(&tree.path(name), || false), accepted);
        }
        assert!(!can_add_to_playlist(&tree.path("mixed"), || true));
        let stream = "https://example.test/live.m3u8";
        assert!(can_add_to_playlist(stream, || false));
        assert_eq!(prepare(vec![stream.into()], false).unwrap(), [stream]);
    }

    #[test]
    fn single_disc_structure_is_preserved_for_native_playlist_expansion() {
        let tree = TestTree::new();
        tree.file("BDMV/MovieObject.bdmv");
        tree.file("BDMV/index.bdmv");
        tree.file("BDMV/STREAM/title.m2ts");
        assert_eq!(prepare(vec![tree.path("")], true).unwrap(), [tree.path("")]);
        assert_eq!(
            prepare(vec![tree.path("")], false).unwrap(),
            [tree.path("BDMV/STREAM/title.m2ts")]
        );
    }

    #[test]
    fn selected_files_filter_and_deduplicate_with_injected_order() {
        let paths = [
            r"media/clip10.mkv",
            r"media/clip2.mkv",
            r"media/CAPTIONS.SRT",
            r"media/clip2.mkv",
            r"media/list.m3u8",
            r"media/custom.format",
        ];
        assert_eq!(
            prepare(paths.map(String::from).into(), true).unwrap(),
            [
                r"media/clip2.mkv",
                r"media/clip10.mkv",
                r"media/custom.format"
            ]
        );
    }

    #[test]
    fn playlist_file_bypass_applies_only_to_single_media_open() {
        assert_eq!(
            prepare(vec!["selection.M3U8".into()], true).unwrap(),
            ["selection.M3U8"]
        );
        assert!(
            prepare(vec!["selection.M3U8".into()], false)
                .unwrap()
                .is_empty()
        );
        assert!(prepare(vec!["valid.mkv".into(), "bad\0file.mkv".into()], true).is_err());
        assert!(prepare(Vec::new(), true).unwrap().is_empty());
    }
}
