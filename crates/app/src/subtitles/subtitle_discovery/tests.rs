use super::find_matches;
use riina_core::subtitle_controls::{AutoLoadMode, AutoLoadPreferences};
use std::path::{Path, PathBuf};

struct TestTree(riina_test_support::TempDir);

impl TestTree {
    fn new() -> Self {
        Self(riina_test_support::TempDir::new("subtitle-discovery").unwrap())
    }

    fn file(&self, path: &str) -> PathBuf {
        let path = self.0.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, []).unwrap();
        path
    }

    fn media(&self) -> PathBuf {
        self.file("Movie.mkv")
    }
}

fn preferences(mode: AutoLoadMode, search_paths: &str) -> AutoLoadPreferences {
    AutoLoadPreferences {
        mode,
        priority_keywords: String::new(),
        search_paths: search_paths.into(),
    }
}

fn find_matching_files(media: &Path, preferences: &AutoLoadPreferences) -> Vec<PathBuf> {
    let absolute = std::path::absolute(media).unwrap();
    find_matches(media, preferences, false, || true)
        .remove(&absolute)
        .unwrap_or_default()
}

#[test]
fn folder_scan_keeps_matches_for_each_episode_and_limits_explicit_open_to_current_file() {
    let tree = TestTree::new();
    let first = tree.file("Café Stories S01 E01.mkv");
    let second = tree.file("Café Stories S01 E02.mkv");
    let third = tree.file("Café Stories S01 E03.mxf");
    let first_sub = tree.file("captions/Café Stories S01 E01.en.srt");
    let second_sub = tree.file("captions/Café Stories S01 E02.en.srt");
    let second_preferred = tree.file("captions/Café Stories S01 E02.fr.srt");
    let mut settings = preferences(AutoLoadMode::Intelligent, "captions");
    settings.priority_keywords = "fr".into();

    let all = find_matches(&first, &settings, true, || true);
    assert_eq!(all[&first], std::slice::from_ref(&first_sub));
    assert_eq!(all[&second], [second_preferred, second_sub]);
    assert!(all[&third].is_empty());
    assert_eq!(
        find_matches(&first, &settings, false, || true),
        [(first, vec![first_sub])].into()
    );
}

#[test]
fn expands_default_child_directory_glob_and_finds_supported_matching_subtitles() {
    let tree = TestTree::new();
    let adjacent = tree.file("Movie.aa.srt");
    let english = tree.file("English/Movie.en.srt");
    tree.file("English/Other.en.srt");
    tree.file("English/Movie.en.txt");
    tree.file(".hidden/Movie.srt");
    let loose = tree.file("Loose/Movie.ass");
    let found = find_matching_files(
        &tree.media(),
        &preferences(AutoLoadMode::Intelligent, "./*"),
    );
    assert_eq!(found, [adjacent, loose, english]);
}

#[test]
fn priority_sort_ignores_search_folder_and_subtitle_extension() {
    let tree = TestTree::new();
    let filename_order = tree.file("srt/Movie.aaa.en.vtt");
    let extension_only = tree.file("captions/Movie.zzz.en.srt");
    let paths = std::env::join_paths([Path::new("captions"), Path::new("srt")])
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let mut settings = preferences(AutoLoadMode::Intelligent, &paths);
    settings.priority_keywords = "srt".into();

    assert_eq!(
        find_matching_files(&tree.media(), &settings),
        [filename_order, extension_only]
    );
}

#[test]
fn explicit_search_paths_are_relative_to_media_and_deduplicated() {
    let tree = TestTree::new();
    let expected = tree.file("captions/Movie.forced.vtt");
    let search_paths = std::env::join_paths([Path::new("captions"), Path::new("captions")])
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        find_matching_files(
            &tree.media(),
            &preferences(AutoLoadMode::Intelligent, &search_paths)
        ),
        [expected]
    );
}

#[test]
fn filename_mode_uses_containment_but_intelligent_mode_requires_a_media_name_prefix() {
    let tree = TestTree::new();
    let media = tree.file("My Movie.mkv");
    let prefix = tree.file("subs/MY MOVIE.en.srt");
    tree.file("subs/alt.My Movie.srt");
    assert_eq!(
        find_matching_files(&media, &preferences(AutoLoadMode::Intelligent, "subs")),
        [prefix]
    );
    assert_eq!(
        find_matching_files(&media, &preferences(AutoLoadMode::Filename, "subs")),
        [
            tree.0.path().join("subs/alt.My Movie.srt"),
            tree.0.path().join("subs/MY MOVIE.en.srt")
        ]
    );
}

#[test]
fn intelligent_mode_matches_same_episode_across_series_filename_styles() {
    let tree = TestTree::new();
    let media = tree.file("Show.S01E02.mkv");
    tree.file("Show.S01E01.mkv");
    tree.file("Show.S01E03.mkv");
    tree.file("Unrelated.Movie.mkv");
    let same_episode = tree.file("Show S01 E02 - French.srt");
    tree.file("Show S01 E01 - French.srt");

    assert_eq!(
        find_matching_files(&media, &preferences(AutoLoadMode::Intelligent, ".")),
        [same_episode]
    );
}

#[test]
fn direct_match_survives_competing_subtitle_series_prefixes() {
    let tree = TestTree::new();
    let media = tree.file("The Other Side - Part 002.mkv");
    tree.file("The Other Side - Part 001.mkv");
    tree.file("The Other Side - Part 003.mkv");
    tree.file("subs/The Other Side - English 001.en.srt");
    tree.file("subs/The Other Side - English 002.en.srt");
    tree.file("subs/The Other Side - English 003.en.srt");
    let direct_match = tree.file("subs/The Other Side - Part 002.en.srt");

    assert_eq!(
        find_matching_files(&media, &preferences(AutoLoadMode::Intelligent, "subs")),
        [direct_match]
    );
}

#[test]
fn intelligent_mode_uses_closest_fuzzy_name_when_no_exact_match_exists() {
    let tree = TestTree::new();
    let expected = tree.file("subs/Mvoie.en.srt");
    tree.file("subs/Other.en.srt");

    assert_eq!(
        find_matching_files(
            &tree.media(),
            &preferences(AutoLoadMode::Intelligent, "subs")
        ),
        [expected]
    );
}

#[test]
fn fuzzy_fallback_does_not_steal_a_neighboring_videos_closer_subtitle() {
    let tree = TestTree::new();
    let expected_for_neighbor = tree.file("subs/Mvoie.en.srt");
    tree.file("Mvoie.mkv");

    assert!(
        find_matching_files(
            &tree.media(),
            &preferences(AutoLoadMode::Intelligent, "subs")
        )
        .is_empty()
    );
    assert!(expected_for_neighbor.exists());
}

#[test]
fn fuzzy_fallback_requires_a_reciprocal_nearest_match() {
    let tree = TestTree::new();
    let media = tree.file("Abcd.mkv");
    tree.file("Abce.mkv");
    tree.file("subs/Abcex.srt");

    assert!(
        find_matching_files(&media, &preferences(AutoLoadMode::Intelligent, "subs")).is_empty()
    );
}

#[test]
fn fuzzy_fallback_is_skipped_when_the_pairing_work_bound_is_reached() {
    let tree = TestTree::new();
    let media = tree.media();
    for index in 0..100 {
        tree.file(&format!("Series.{index:03}.mkv"));
        tree.file(&format!("subs/Captions.{index:03}.srt"));
    }

    assert!(
        find_matching_files(&media, &preferences(AutoLoadMode::Intelligent, "subs")).is_empty()
    );
}

#[test]
fn fuzzy_fallback_does_not_cross_an_episode_number() {
    let tree = TestTree::new();
    let media = tree.file("Show.S01E02.mkv");
    let other_episode = tree.file("subs/Show.S01E01.en.srt");
    tree.file("Show.S01E01.mkv");
    tree.file("Show.S01E03.mkv");

    assert!(
        find_matching_files(&media, &preferences(AutoLoadMode::Intelligent, "subs")).is_empty()
    );
    assert!(other_episode.exists());
}

#[test]
fn disabled_mode_does_not_scan_or_load_candidate_files() {
    let tree = TestTree::new();
    tree.file("subs/Movie.srt");
    assert!(
        find_matching_files(&tree.media(), &preferences(AutoLoadMode::Disabled, "subs")).is_empty()
    );
}

#[test]
fn discovery_runs_once_for_each_active_file_and_retries_after_preference_changes() {
    let mut controller = super::AutoDiscovery::default();
    let mut state = riina_core::Playback {
        generation: 4,
        phase: riina_core::Phase::Playing,
        playlist: vec![riina_core::PlaylistEntry {
            id: 1,
            filename: "movie.mkv".into(),
            title: None,
            current: true,
            playing: true,
        }]
        .into(),
        ..riina_core::Playback::default()
    };
    let mut preferences = preferences(AutoLoadMode::Intelligent, "subs");
    assert_eq!(
        controller.observe(&state, &preferences),
        Some((4, PathBuf::from("movie.mkv")))
    );
    assert_eq!(controller.observe(&state, &preferences), None);
    preferences.search_paths = "captions".into();
    assert_eq!(
        controller.observe(&state, &preferences),
        Some((4, PathBuf::from("movie.mkv")))
    );
    preferences.mode = AutoLoadMode::Disabled;
    assert_eq!(controller.observe(&state, &preferences), None);
    preferences.mode = AutoLoadMode::Intelligent;
    assert_eq!(
        controller.observe(&state, &preferences),
        Some((4, PathBuf::from("movie.mkv")))
    );
    assert_eq!(controller.observe(&state, &preferences), None);
    state.generation = 5;
    assert_eq!(
        controller.observe(&state, &preferences),
        Some((5, PathBuf::from("movie.mkv")))
    );
    let mut rows = state.playlist.to_vec();
    rows[0].filename = "https://example.invalid/movie.mkv".into();
    state.playlist = rows.into();
    state.generation = 6;
    assert_eq!(controller.observe(&state, &preferences), None);
}
