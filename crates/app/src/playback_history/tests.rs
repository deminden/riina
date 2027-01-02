use super::*;
use riina_core::PlaylistEntry;

use riina_test_support::TempDir;

fn entries() -> Vec<riina_core::playback_history::Entry> {
    ["first", "second", "third"]
        .into_iter()
        .map(|name| riina_core::playback_history::Entry {
            path: format!("https://media.example/{name}.mkv"),
            title: None,
            watch_later_key: None,
            date_ms: 1,
            progress: None,
            duration: 60.0,
        })
        .collect()
}

#[test]
fn selected_history_rows_are_removed_in_one_persisted_change() {
    let temp = TempDir::new("riina-history-batch").unwrap();
    let path = temp.path().join("history.json");
    let original = entries();
    let mut history =
        PlaybackHistoryState::with_persistence(original.clone(), Some(path.clone()), None);
    let revision = history.revision();
    assert_eq!(
        history
            .remove_paths([
                original[0].path.as_str(),
                original[2].path.as_str(),
                original[0].path.as_str(),
                "missing"
            ])
            .unwrap(),
        2
    );
    assert_eq!(history.revision(), revision + 1);
    assert_eq!(history.entries(), &original[1..2]);
    assert_eq!(
        crate::playback_history_store::load(&path).unwrap(),
        history.entries()
    );
    assert_eq!(
        history.remove_paths([original[0].path.as_str()]).unwrap(),
        0
    );
    assert_eq!(history.revision(), revision + 1);
}

#[test]
fn a_failed_history_batch_keeps_every_row_and_revision() {
    let temp = TempDir::new("riina-history-blocked").unwrap();
    let blocked_parent = temp.path().join("blocked");
    std::fs::write(&blocked_parent, "not a directory").unwrap();
    let original = entries();
    let mut history = PlaybackHistoryState::with_persistence(
        original.clone(),
        Some(blocked_parent.join("history.json")),
        None,
    );
    let revision = history.revision();
    assert!(
        history
            .remove_paths(original.iter().map(|entry| entry.path.as_str()))
            .is_err()
    );
    assert_eq!(history.entries(), original);
    assert_eq!(history.revision(), revision);
}

#[test]
fn playback_history_records_a_loaded_media_once_per_generation() {
    let mut state = PlaybackHistoryState::default();
    let media = "https://MEDIA.example:443/play/../sample.mp4?key=a%2Fb";
    let mut playback = Playback {
        generation: 1,
        phase: Phase::Playing,
        position: Some(15.0),
        duration: Some(80.0),
        ..Playback::default()
    };
    playback.playlist = vec![PlaylistEntry {
        id: 1,
        filename: media.into(),
        title: None,
        current: true,
        playing: true,
    }]
    .into();

    state.observe(1, &playback, true);
    let first = state.entries().first().unwrap().clone();
    assert_eq!(first.path, media);
    assert_eq!(first.progress, None);
    assert_eq!(first.duration, 80.0);
    assert!(first.date_ms > 0);

    playback.position = Some(42.0);
    state.observe(1, &playback, true);
    assert_eq!(state.entries(), std::slice::from_ref(&first));

    playback.generation = 2;
    state.observe(1, &playback, true);
    assert_eq!(state.entries().len(), 1);
    assert_eq!(state.entries()[0].path, media);
    assert!(state.entries()[0].date_ms >= first.date_ms);
}

#[test]
fn playback_history_is_saved_when_a_media_generation_is_first_observed() {
    let temp = TempDir::new("riina-history-observed").unwrap();
    let path = temp.path().join("history.json");
    let mut state = PlaybackHistoryState::with_persistence(Vec::new(), Some(path.clone()), None);
    let mut playback = Playback {
        generation: 1,
        phase: Phase::Playing,
        duration: Some(90.0),
        ..Playback::default()
    };
    playback.playlist = vec![PlaylistEntry {
        id: 1,
        filename: "C:/media/movie.mkv".into(),
        title: None,
        current: true,
        playing: true,
    }]
    .into();

    state.observe(1, &playback, true);

    state.save_now();
    let saved = crate::playback_history_store::load(&path).unwrap();
    assert_eq!(saved, state.entries());
    assert_eq!(saved.len(), 1);
}

#[test]
fn playback_history_fills_late_metadata_without_resetting_visit_or_progress() {
    let temp = TempDir::new("riina-history-late").unwrap();
    let path = temp.path().join("history.json");
    let mut history = PlaybackHistoryState::with_persistence(Vec::new(), Some(path.clone()), None);
    let mut playback = Playback {
        generation: 1,
        phase: Phase::Paused,
        title: "late.wav".into(),
        playlist: vec![PlaylistEntry {
            id: 1,
            filename: "C:/media/late.wav".into(),
            title: None,
            current: true,
            playing: true,
        }]
        .into(),
        ..Playback::default()
    };
    history.observe(1, &playback, true);
    assert_eq!(history.entries()[0].duration, 0.0);
    assert_eq!(history.entries()[0].title, None);
    history.entries[0].progress = Some(30.0);
    let date = history.entries()[0].date_ms;
    let revision = history.revision();
    playback.duration = Some(60.0);
    playback.title = "L'été à Paris".into();
    history.observe(1, &playback, true);
    assert_eq!(history.entries().len(), 1);
    assert_eq!(history.entries()[0].duration, 60.0);
    assert_eq!(history.entries()[0].title.as_deref(), Some("L'été à Paris"));
    assert_eq!(history.entries()[0].progress, Some(30.0));
    assert_eq!(history.entries()[0].date_ms, date);
    assert_eq!(history.revision(), revision + 1);
    history.save_now();
    let saved = crate::playback_history_store::load(&path).unwrap();
    assert_eq!(
        saved,
        [Entry {
            progress: None,
            ..history.entries()[0].clone()
        }]
    );
    for duration in [60.0, 0.0, -1.0, f64::NAN, f64::INFINITY] {
        playback.duration = Some(duration);
        history.observe(1, &playback, true);
        assert_eq!(history.revision(), revision + 1);
        assert_eq!(history.entries()[0].duration, 60.0);
    }
    playback.duration = Some(90.0);
    history.observe(1, &playback, false);
    assert_eq!(history.revision(), revision + 1);
}

fn visit(filename: String, generation: u64, ignore_path: bool) -> Playback {
    Playback {
        generation,
        phase: Phase::Playing,
        active_playlist_entry: Some(1),
        ignore_path_in_watch_later_config: Some(ignore_path),
        playlist: vec![PlaylistEntry {
            id: 1,
            filename,
            title: None,
            current: true,
            playing: true,
        }]
        .into(),
        ..Playback::default()
    }
}

#[test]
fn relative_and_absolute_playback_share_the_reopen_path_and_saved_position() {
    let temp = TempDir::new("riina-history-relative-path").unwrap();
    let name = "#Café episode.mkv";
    let absolute = std::path::absolute(name).unwrap();
    let reference = url::Url::from_file_path(&absolute).unwrap();
    let mut history = PlaybackHistoryState::default();
    history.observe(1, &visit(name.into(), 1, false), true);

    let entry = &history.entries()[0];
    assert_eq!(entry.path, reference.as_str());
    let key = entry.watch_later_key.clone().unwrap();
    std::fs::write(temp.path().join(key.as_str()), "start=12.75\n").unwrap();
    for filename in [name, reference.as_str(), absolute.to_str().unwrap()] {
        assert_eq!(
            playback_history_store::progress_from_watch_later(filename, temp.path(), false),
            Some(12.75)
        );
    }

    history.observe(
        1,
        &visit(absolute.into_os_string().into_string().unwrap(), 2, false),
        true,
    );
    assert_eq!(history.entries().len(), 1);
    assert_eq!(history.entries()[0].watch_later_key.as_ref(), Some(&key));
}

#[cfg(unix)]
#[test]
fn a_file_url_keeps_the_played_path_and_its_resume_key_across_parent_components() {
    let native = "/media/current/../Episode #2%20.mkv";
    let reference = url::Url::from_file_path(native).unwrap().to_string();
    for ignore_path in [false, true] {
        let mut history = PlaybackHistoryState::default();
        history.observe(1, &visit(native.into(), 1, ignore_path), true);
        let key = history.entries()[0].watch_later_key.clone().unwrap();
        history.observe(1, &visit(reference.clone(), 2, ignore_path), true);
        assert_eq!(history.entries().len(), 1);
        let entry = &history.entries()[0];
        assert_eq!(entry.path, reference);
        assert_eq!(entry.watch_later_key.as_ref(), Some(&key));
    }
}

#[test]
fn history_uses_the_native_key_to_match_moved_files_only_when_mpv_does() {
    let temp = TempDir::new("riina-history-native-key").unwrap();
    let archive = temp.path().join("history.json");
    let original = temp.path().join("original").join("clip.mkv");
    let moved = temp.path().join("moved").join("clip.mkv");
    let original_name = original.to_str().unwrap();
    let moved_name = moved.to_str().unwrap();
    for ignore_path in [false, true] {
        let mut history =
            PlaybackHistoryState::with_persistence(Vec::new(), Some(archive.clone()), None);
        history.observe(1, &visit(original_name.into(), 1, ignore_path), true);
        let original_key = history.entries()[0].watch_later_key.clone();
        history.observe(1, &visit(moved_name.into(), 2, ignore_path), true);
        assert_eq!(history.entries().len(), if ignore_path { 1 } else { 2 });
        let newest = &history.entries()[0];
        assert_eq!(
            newest.path,
            url::Url::from_file_path(&moved).unwrap().as_str()
        );
        assert_eq!(newest.watch_later_key == original_key, ignore_path);
        history.save_now();
        let entries = playback_history_store::load(&archive).unwrap();
        assert_eq!(entries, history.entries());
    }
}

#[cfg(windows)]
#[test]
fn history_keeps_local_spellings_that_a_file_url_changes() {
    let mut history = PlaybackHistoryState::default();
    for (generation, filename) in [
        r"\\SERVER\share\Café #100%.mkv",
        r"\\?\C:\Media\Café #100%.mkv",
        "C:/Media/Café #100%.mkv",
    ]
    .into_iter()
    .enumerate()
    {
        history.observe(
            1,
            &visit(filename.into(), generation as u64 + 1, false),
            true,
        );
        let entry = &history.entries()[0];
        assert_eq!(entry.path, filename);
        assert_eq!(
            entry.watch_later_key,
            playback_history_store::watch_later_key(filename, false)
        );
    }
}

#[test]
fn active_decoder_associates_metadata_with_its_own_latest_visit() {
    let media = "https://media.example/active.mkv";
    let mut old = visit(media.into(), 1, false);
    let mut playlist = old.playlist.to_vec();
    playlist[0].current = false;
    playlist.push(PlaylistEntry {
        id: 2,
        filename: "https://media.example/next.mkv".into(),
        title: None,
        current: true,
        playing: false,
    });
    old.playlist = playlist.into();
    let mut history = PlaybackHistoryState::default();
    history.observe(1, &old, true);
    assert_eq!(history.entries()[0].path, media);

    let mut latest = visit(media.into(), 1, false);
    latest.duration = Some(80.0);
    latest.title = "The newest visit".into();
    history.observe(2, &latest, true);
    let revision = history.revision();
    old.duration = Some(45.0);
    old.title = "Metadata from a different player".into();
    history.observe(1, &old, true);
    assert_eq!(history.revision(), revision);
    assert_eq!(history.entries().len(), 1);
    assert_eq!(history.entries()[0].duration, 80.0);
    assert_eq!(
        history.entries()[0].title.as_deref(),
        Some("The newest visit")
    );
    history.release_session(1);
    assert_eq!(history.observed_sessions.len(), 1);
}

#[test]
fn clearing_errors_keep_the_settings_messages() {
    assert_eq!(
        HistoryClearError::Unavailable.to_string(),
        "Could not clear playback history: history is unavailable"
    );
    assert_eq!(
        HistoryClearError::Clear(playback_history_store::HistoryStoreError::InvalidEntries)
            .to_string(),
        "Could not clear playback history: Playback history contains invalid entries"
    );
    assert_eq!(
        HistoryClearError::Follow("Recent files were not updated.".into()).to_string(),
        "Playback history cleared. Recent files were not updated."
    );
}
