//! Keep each selected reference intact until its destination window is chosen.
use super::MediaOpenError;
use crate::file_selection;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

fn local_target(reference: &str) -> Option<PathBuf> {
    if reference.contains("://") {
        return None;
    }
    Path::new(reference).canonicalize().ok()
}

pub(crate) struct PlayerSelection {
    pub(crate) paths: Vec<String>,
    pub(crate) duplicate_reference: Option<String>,
    pub(crate) explicit_playlist: bool,
}

pub(super) fn prepare_new_players(
    references: Vec<String>,
    preferences: &riina_core::Preferences,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<PlayerSelection>, MediaOpenError> {
    if preferences.group_simultaneous_opens_in_playlist && references.len() > 1 {
        let paths = file_selection::prepare_cancellable(references, true, &cancelled)?;
        return Ok((!paths.is_empty())
            .then_some(PlayerSelection {
                paths,
                duplicate_reference: None,
                explicit_playlist: false,
            })
            .into_iter()
            .collect());
    }

    let references = file_selection::resolve_selection(references, &cancelled)?;
    let deduplicate = !preferences.allow_duplicate_players && references.len() > 1;
    let mut names = HashSet::new();
    let mut targets = HashSet::new();
    let mut players = Vec::new();
    for reference in &references {
        if cancelled() {
            return Err(MediaOpenError::Cancelled);
        }
        if deduplicate && !names.insert(reference) {
            continue;
        }
        let target = if deduplicate {
            local_target(reference)
        } else {
            None
        };
        if target.as_ref().is_some_and(|path| targets.contains(path)) {
            continue;
        }
        let paths = file_selection::prepare_resolved(vec![reference.clone()], true, &cancelled)?;
        if !paths.is_empty() {
            // A filtered name must not hide a playable link to the same file.
            targets.extend(target);
            players.push(PlayerSelection {
                paths,
                duplicate_reference: Some(reference.clone()),
                explicit_playlist: false,
            });
        }
    }
    Ok(players)
}

pub(crate) fn duplicate_player(
    reference: &str,
    allow_duplicate_players: bool,
    current_media: impl Iterator<Item = Option<String>>,
) -> Option<usize> {
    if reference.is_empty() || allow_duplicate_players {
        return None;
    }
    let mut target = None;
    current_media.enumerate().find_map(|(index, media)| {
        let open = media?;
        if open == reference {
            return Some(index);
        }
        if open.contains("://") {
            return None;
        }
        let requested = target
            .get_or_insert_with(|| local_target(reference))
            .as_ref()?;
        (local_target(&open)? == *requested).then_some(index)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_core::Preferences;

    #[test]
    fn separate_opens_compare_existing_paths_and_keep_the_first_spelling() {
        let scratch = riina_test_support::TempDir::new("open-path-identity").unwrap();
        let path = |name: &str| {
            scratch
                .path()
                .join(name)
                .into_os_string()
                .into_string()
                .unwrap()
        };
        let clip = path("clip.mp4");
        let second = path("./clip.mp4");
        let missing = path("missing.mov");
        let other = path("./missing.mov");
        std::fs::write(&clip, []).unwrap();

        let selected = vec![second.clone(), clip.clone(), missing.clone(), other.clone()];
        let players = prepare_new_players(selected, &Preferences::default(), || false).unwrap();
        let names: Vec<_> = players
            .into_iter()
            .map(|p| p.duplicate_reference.unwrap())
            .collect();
        assert_eq!(names, [second.clone(), missing, other]);
        let open = [None, Some(path("other.mkv")), Some(second)];
        assert_eq!(duplicate_player(&clip, false, open.into_iter()), Some(2));
    }

    #[cfg(unix)]
    #[test]
    fn a_filtered_link_cannot_hide_a_playable_target() {
        let scratch = riina_test_support::TempDir::new("open-link").unwrap();
        let target = scratch.path().join("movie.mp4");
        let link = scratch.path().join("captions.srt");
        std::fs::write(&target, []).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let target = target.into_os_string().into_string().unwrap();
        let link = link.into_os_string().into_string().unwrap();
        let players = prepare_new_players(
            vec![link, target.clone(), target.clone()],
            &Preferences::default(),
            || false,
        )
        .unwrap();
        assert_eq!(players.len(), 1);
        assert_eq!(players[0].paths, [target]);
    }

    #[test]
    fn separate_opens_keep_each_folder_and_playlist_in_one_window() {
        let scratch = riina_test_support::TempDir::new("open-reference-groups").unwrap();
        let path = |name: &str| scratch.path().join(name).to_string_lossy().into_owned();
        let folder = path("folder");
        let playlist = path("list.m3u");
        let clip = |name: &str| {
            std::path::Path::new(&folder)
                .join(name)
                .to_string_lossy()
                .into_owned()
        };
        let clip2 = clip("clip2.avi");
        let clip10 = clip("clip10.mkv");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(&clip10, []).unwrap();
        std::fs::write(&clip2, []).unwrap();
        std::fs::write(&playlist, "clip.avi\n").unwrap();

        let broken = path("broken internet shortcut.url");
        std::fs::write(&broken, "[InternetShortcut]\r\n").unwrap();
        let requests = vec![playlist.clone(), folder.clone(), broken, folder.clone()];
        let mut prefs = Preferences::default();
        let separate = prepare_new_players(requests.clone(), &prefs, || false).unwrap();
        assert_eq!(separate.len(), 2);
        assert_eq!(separate[0].paths, std::slice::from_ref(&playlist));
        assert_eq!(separate[1].paths, [clip2.clone(), clip10.clone()]);
        assert_eq!(
            separate[1].duplicate_reference.as_deref(),
            Some(folder.as_str())
        );

        prefs.allow_duplicate_players = true;
        assert_eq!(
            prepare_new_players(requests.clone(), &prefs, || false)
                .unwrap()
                .len(),
            3
        );

        prefs.group_simultaneous_opens_in_playlist = true;
        let grouped = prepare_new_players(requests, &prefs, || false).unwrap();
        assert_eq!(grouped.len(), 1);
        assert_eq!(grouped[0].paths, [clip2, clip10]);
        assert_eq!(grouped[0].duplicate_reference, None);

        let single = prepare_new_players(vec![playlist], &prefs, || false).unwrap();
        assert!(single[0].duplicate_reference.is_some());
    }

    #[test]
    fn a_grouped_request_with_one_playable_file_still_bypasses_duplicate_filtering() {
        let prefs = Preferences {
            group_simultaneous_opens_in_playlist: true,
            ..Preferences::default()
        };
        let groups =
            prepare_new_players(vec!["list.m3u".into(), "clip.avi".into()], &prefs, || false)
                .unwrap();
        assert_eq!(groups[0].paths, ["clip.avi"]);
        assert_eq!(groups[0].duplicate_reference, None);

        let open = || [None, Some("clip.avi".into())].into_iter();
        assert_eq!(duplicate_player("clip.avi", false, open()), Some(1));
        assert_eq!(duplicate_player("clip.avi", true, open()), None);
        assert_eq!(duplicate_player("", false, open()), None);
    }

    #[test]
    fn shortcuts_share_their_stream_identity_with_direct_opens() {
        let scratch = riina_test_support::TempDir::new("open-shortcut-groups").unwrap();
        let url = "https://example.test/clip%20one.mkv?key=%2f+Z";
        let shortcut = |name| {
            let path = scratch.path().join(name);
            std::fs::write(&path, format!("[InternetShortcut]\r\nURL={url}\r\n")).unwrap();
            path.into_os_string().into_string().unwrap()
        };
        let paths = vec![
            shortcut("first.url"),
            "https://example.test/clip one.mkv?key=%2f+Z".into(),
            shortcut("second.url"),
        ];
        let mut preferences = Preferences::default();
        let players = prepare_new_players(paths.clone(), &preferences, || false).unwrap();
        assert_eq!(players.len(), 1);
        assert_eq!(players[0].duplicate_reference.as_deref(), Some(url));
        assert_eq!(players[0].paths, [url]);

        preferences.allow_duplicate_players = true;
        let players = prepare_new_players(paths, &preferences, || false).unwrap();
        assert_eq!(players.len(), 3);
        assert!(players.iter().all(|player| player.paths == [url]));
    }
}
