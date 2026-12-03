use super::*;

#[test]
#[ignore = "requires provisioned libmpv; verifies stable external queue editing"]
fn confirmed_playlist_insertion_selects_the_new_native_entry() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let path = root
        .join("tests/fixtures/catalog.mkv")
        .to_string_lossy()
        .into_owned();
    harness.send(Command::SetPauseWhenOpen(true)).unwrap();
    harness
        .send(Command::OpenPlaylist(vec![path.clone()]))
        .unwrap();
    let loaded = harness.wait(|state| state.phase == Phase::Paused && state.playlist.len() == 1);
    let original = loaded.playlist[0].id;
    assert_eq!(loaded.active_playlist_entry, Some(original));

    harness
        .send(Command::InsertPlaylistTrack {
            path: path.clone(),
            after_id: None,
            make_current: false,
        })
        .unwrap();
    let expanded = harness.wait(|state| state.playlist.len() == 2);
    let leading = expanded.playlist[0].id;
    assert_eq!(expanded.playlist[1].id, original);
    assert_eq!(expanded.generation, loaded.generation);
    assert_eq!(expanded.active_playlist_entry, Some(original));

    harness
        .send(Command::InsertPlaylistTrack {
            path,
            after_id: Some(leading),
            make_current: true,
        })
        .unwrap();
    let selected = harness.wait(|state| {
        state.generation > loaded.generation
            && state.phase == Phase::Paused
            && state.playlist.len() == 3
    });
    let inserted = selected.playlist[1].id;
    assert_ne!(inserted, leading);
    assert_ne!(inserted, original);
    assert_eq!(selected.playlist[2].id, original);
    assert_eq!(selected.active_playlist_entry, Some(inserted));
    assert_eq!(selected.error(), None);

    harness.send(Command::SetPlaylistShuffle(true)).unwrap();
    harness.send(Command::SetPlaylistShuffle(true)).unwrap();
    harness.send(Command::SubtitleDelay(0.25)).unwrap();
    let shuffled = harness.wait(|state| (state.subtitle_delay - 0.25).abs() < 0.001);
    assert!(shuffled.playlist_shuffled);
    assert_eq!(shuffled.active_playlist_entry, Some(inserted));
}

#[test]
#[ignore = "requires provisioned libmpv; verifies playlist sorting and current entry identity"]
fn playlist_sort_compares_unicode_keys_without_changing_native_filenames() {
    use riina_core::playlist::PlaylistSort;

    let root = fixture_root();
    let directory = riina_test_support::TempDir::new("native-playlist-unicode-sort").unwrap();
    let fixture = root.join("tests/fixtures/moving-square.avi");
    let path = |name| directory.path().join(name);
    let current = path("Cafeteria.avi");
    std::fs::copy(fixture, &current).unwrap();
    let paths = [current, path("Cafe\u{301}.avi"), path("Café.avi")]
        .map(|path| path.into_os_string().into_string().unwrap());
    let harness = Harness::start(&root).unwrap();
    harness.send(Command::SetPauseWhenOpen(true)).unwrap();
    harness.send(Command::OpenPlaylist(paths.to_vec())).unwrap();
    let opened = harness.wait(|state| state.phase == Phase::Paused && state.playlist.len() == 3);
    let entries = &opened.playlist[..];
    let active = entries[0].id;
    let first_order = entry_ids(&opened).collect::<Vec<_>>();
    let reverse_order = [entries[1].id, entries[2].id, active];

    harness
        .send(Command::SortPlaylist(PlaylistSort::FilenameDescending))
        .unwrap();
    let descending = harness.wait(|state| entry_ids(state).eq(reverse_order));
    assert_eq!(descending.active_playlist_entry, Some(active));
    assert_eq!(descending.generation, opened.generation);
    assert!(descending.paused);
    assert_eq!(descending.playlist[0].filename, paths[1]);
    assert_eq!(descending.playlist[1].filename, paths[2]);

    harness
        .send(Command::SortPlaylist(PlaylistSort::PathAscending))
        .unwrap();
    let ascending = harness.wait(|state| entry_ids(state).eq(first_order.iter().copied()));
    assert_eq!(ascending.active_playlist_entry, Some(active));
    assert_eq!(ascending.generation, opened.generation);
    assert!(ascending.paused);
    assert_eq!(ascending.error(), None);
}

#[test]
#[ignore = "requires provisioned libmpv; checks a playlist larger than the native event queue"]
fn large_playlist_open_sort_and_queued_remove_preserve_playback_and_identity() {
    use riina_core::PlaylistChange;
    use riina_core::playlist::PlaylistSort;
    use std::num::NonZeroUsize;

    let root = fixture_root();
    let directory = riina_test_support::TempDir::new("native-playlist-sort-remove").unwrap();
    let count = 1105;
    let first = directory.path().join("clip-0000.wav");
    std::fs::copy(root.join("tests/fixtures/long-silence.wav"), &first).unwrap();
    // Exceed the plugin reply limit without increasing the native command count.
    let parameter = "a".repeat(1_024);
    let mut paths = vec![first.into_os_string().into_string().unwrap()];
    paths.extend(
        (1..count).map(|index| format!("https://example.test/clip-{index:04}.wav?k={parameter}")),
    );
    // Keep the 1 kHz fixture's null-audio clock running during the long edit.
    let harness =
        Harness::with_options(&root, vec![("ao-null-outburst".into(), "128".into())]).unwrap();
    harness.send(Command::SetPauseWhenOpen(true)).unwrap();
    harness.send(Command::OpenPlaylist(paths)).unwrap();
    let added = PlaylistChange::Added(NonZeroUsize::new(count).unwrap());
    let opened = harness.wait(|state| {
        state.error().is_some()
            || (state.phase == Phase::Paused
                && state.playlist.len() == count
                && state
                    .playlist_feedback
                    .is_some_and(|feedback| feedback.change == added))
    });
    assert_eq!(opened.error(), None);
    let removed = opened.playlist[1].id;
    let expected = entry_ids(&opened)
        .rev()
        .filter(|id| *id != removed)
        .collect::<Vec<_>>();

    harness
        .send(Command::SortPlaylist(PlaylistSort::FilenameDescending))
        .unwrap();
    harness
        .send(Command::RemovePlaylistIds(vec![removed]))
        .unwrap();
    let edited =
        harness.wait(|state| state.error().is_some() || state.playlist.len() == expected.len());
    assert_eq!(edited.error(), None);
    assert!(edited.playlist.iter().all(|entry| entry.id != removed));
    assert_eq!(entry_ids(&edited).collect::<Vec<_>>(), expected);
    assert_eq!(edited.active_playlist_entry, opened.active_playlist_entry);
    assert_eq!(edited.generation, opened.generation);
    assert!(edited.paused);

    harness.send(Command::SetPaused(false)).unwrap();
    let playing = harness.wait(|state| state.phase == Phase::Playing && state.position.is_some());
    let start = playing.position.unwrap();
    let sender = harness.player.command_sender();
    let deadline = || std::time::Instant::now() + std::time::Duration::from_secs(12);
    sender
        .run_plugin_command(
            Command::SortPlaylist(PlaylistSort::FilenameAscending),
            deadline(),
        )
        .unwrap();
    let error = sender
        .read_mpv_property("playlist", riina_mpv::MpvPropertyFormat::Node, deadline())
        .unwrap_err();
    assert!(error.to_string().contains("plugin event limit"));
    // Playback updates can carry intermediate snapshots while a paced sort runs.
    let continued = harness.wait(|state| {
        state.position.is_some_and(|position| position > start)
            && state
                .playlist
                .iter()
                .map(|entry| &entry.id)
                .eq(expected.iter().rev())
    });
    assert_eq!(
        continued.active_playlist_entry,
        opened.active_playlist_entry
    );
    assert_eq!(continued.generation, opened.generation);
    assert_eq!(continued.phase, Phase::Playing);
    assert_eq!(continued.error(), None);
}

#[test]
#[ignore = "requires provisioned libmpv; verifies a stable playlist move during playback"]
fn stable_playlist_move_resolves_both_rows_after_an_insertion() {
    use riina_core::PlaylistChange;
    use std::num::NonZeroUsize;
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let path = |name| {
        root.join("tests/fixtures")
            .join(name)
            .to_string_lossy()
            .into_owned()
    };
    harness
        .send(Command::Load(path("moving-square.avi")))
        .unwrap();
    harness.wait(|state| state.phase == Phase::Playing);
    harness.send(Command::SetPaused(true)).unwrap();
    let sender = harness.player.command_sender();
    let two_added = PlaylistChange::Added(NonZeroUsize::new(2).unwrap());
    sender
        .send_playlist_edit(Command::AppendFiles(vec![
            path("catalog.mkv"),
            path("external-tone.wav"),
        ]))
        .unwrap();
    let loaded = harness.wait(|state| {
        state.paused
            && state.playlist.len() == 3
            && state
                .playlist_feedback
                .is_some_and(|feedback| feedback.change == two_added)
    });
    let appended = loaded.playlist_feedback.unwrap();
    assert_eq!(appended.generation, loaded.generation);
    let ids = [
        loaded.playlist[0].id,
        loaded.playlist[1].id,
        loaded.playlist[2].id,
    ];
    sender
        .send_playlist_edit(Command::InsertPlaylistFilesBefore {
            paths: vec![path("hdr-hlg.mkv")],
            before_id: Some(ids[1]),
        })
        .unwrap();
    let inserted = harness.wait(|state| {
        state.playlist.len() == 4
            && state.playlist_feedback.is_some_and(|feedback| {
                feedback.sequence > appended.sequence
                    && feedback.change == PlaylistChange::Added(NonZeroUsize::MIN)
            })
            && std::path::Path::new(&state.playlist[1].filename)
                .file_name()
                .is_some_and(|name| name == "hdr-hlg.mkv")
    });
    let inserted_id = inserted.playlist[1].id;
    harness
        .send(Command::MovePlaylistIdBefore {
            id: ids[0],
            before_id: ids[2],
        })
        .unwrap();
    let moved = harness.wait(|state| entry_ids(state).eq([inserted_id, ids[1], ids[0], ids[2]]));
    assert_eq!(moved.generation, loaded.generation);
    assert!(moved.paused && moved.playlist[2].current);
    assert_eq!(moved.error(), None);

    harness
        .send(Command::QueuePlaylistIdsNext(vec![
            ids[0],
            ids[2],
            inserted_id,
        ]))
        .unwrap();
    let queued = harness.wait(|state| entry_ids(state).eq([ids[1], ids[0], inserted_id, ids[2]]));
    assert_eq!(queued.generation, loaded.generation);
    assert!(queued.paused && queued.playlist[1].current);

    harness
        .send(Command::MovePlaylistIdsBefore {
            ids: vec![ids[2], ids[1]],
            before_id: Some(inserted_id),
        })
        .unwrap();
    let dropped = harness.wait(|state| entry_ids(state).eq([ids[0], ids[1], ids[2], inserted_id]));
    assert_eq!(dropped.generation, loaded.generation);
    assert!(dropped.paused && dropped.playlist[0].current);

    sender.send_playlist_edit(Command::ClearPlaylist).unwrap();
    let cleared = harness.wait(|state| {
        state.playlist.len() == 1
            && state
                .playlist_feedback
                .is_some_and(|feedback| feedback.change == PlaylistChange::Cleared)
    });
    assert_eq!(cleared.generation, loaded.generation);
    assert_eq!(cleared.position, dropped.position);
    assert_eq!(cleared.playlist[0].id, ids[0]);
    assert!(cleared.paused && cleared.playlist[0].current);
    assert_eq!(cleared.error(), None);
    assert!(!cleared.folder_discovery_allowed);
    sender
        .send_for_media(
            cleared.generation,
            Command::InsertPlaylistFilesAroundCurrent {
                before: vec![path("catalog.mkv")],
                after: vec![path("external-tone.wav")],
            },
        )
        .unwrap();
    sender.send(Command::SetMuted(true)).unwrap();
    let after_delayed_discovery = harness.wait(|state| state.muted);
    assert_eq!(after_delayed_discovery.playlist, cleared.playlist);

    sender
        .send_playlist_edit(Command::InsertPlaylistFilesBefore {
            paths: vec![path("catalog.mkv")],
            before_id: Some(ids[1]),
        })
        .unwrap();
    let rejected = harness.wait(|state| state.error().is_some());
    assert_eq!(rejected.playlist_feedback, cleared.playlist_feedback);
    assert_eq!(rejected.playlist, cleared.playlist);
}

#[test]
#[ignore = "requires provisioned libmpv; verifies ordered multi-file replacement and resume"]
fn multi_file_open_replaces_old_playlist_and_resumes() {
    let root = fixture_root();
    let fixture = |name: &str| {
        root.join("tests/fixtures")
            .join(name)
            .to_str()
            .unwrap()
            .trim_start_matches(r"\\?\")
            .to_owned()
    };
    let harness = Harness::start(&root).unwrap();
    harness.send(Command::Load(fixture("catalog.mkv"))).unwrap();
    harness.wait(|state| state.position.is_some_and(|p| p > 0.1));
    harness.send(Command::TogglePause).unwrap();
    let old = harness.wait(|state| state.phase == Phase::Paused);
    let paths = vec![
        fixture("moving-square.avi"),
        fixture("hdr-hlg.mkv"),
        fixture("external-tone.wav"),
    ];
    harness.send(Command::OpenFiles(paths.clone())).unwrap();
    let opened = harness.wait(|state| {
        state.playlist.len() == 3
            && state.generation > old.generation
            && state.playlist[0].filename == paths[0]
            && state.playlist[0].current
            && state.playlist_feedback.is_some_and(|feedback| {
                matches!(feedback.change, riina_core::PlaylistChange::Added(count) if count.get() == 3)
                    && feedback.generation == state.generation
            })
            && state
                .duration
                .is_some_and(|duration| (duration - 5.0).abs() < 0.1)
            && state.position.is_some_and(|p| p > 0.1)
            && !state.paused
    });
    assert_eq!(opened.error(), None);
    assert_eq!(
        opened
            .playlist
            .iter()
            .map(|entry| &entry.filename)
            .collect::<Vec<_>>(),
        paths.iter().collect::<Vec<_>>()
    );
    harness.send(Command::PlaylistNext).unwrap();
    let next = harness.wait(|state| {
        state.playlist.get(1).is_some_and(|entry| entry.current)
            && state
                .video
                .as_ref()
                .is_some_and(|video| video.gamma.as_deref() == Some("hlg"))
            && state.position.is_some_and(|p| p > 0.1)
    });
    assert_eq!(next.error(), None);
    assert!(!next.paused);
    drop(harness);
}

#[test]
#[ignore = "requires provisioned libmpv; reopens an exported playlist in another directory"]
fn exported_playlist_reopens_relative_media_from_another_directory() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let directory = riina_test_support::TempDir::new("playlist-export-import").unwrap();
    let cwd = std::env::current_dir().unwrap();
    let relative = root
        .strip_prefix(&cwd)
        .map_or_else(
            |_| {
                assert!(cwd.ends_with("crates/mpv"));
                PathBuf::from("../..")
            },
            std::path::Path::to_path_buf,
        )
        .join("tests/fixtures/catalog.mkv");
    let expected = std::fs::canonicalize(&relative).unwrap();
    let local = relative.to_str().unwrap().to_owned();
    let stream = "http://127.0.0.1:9/video.mkv?sig=A%2fb+Z";

    harness.send(Command::SetPauseWhenOpen(true)).unwrap();
    harness
        .send(Command::OpenFiles(vec![
            local.clone(),
            stream.into(),
            local,
        ]))
        .unwrap();
    let original = harness.wait(|state| state.phase == Phase::Paused && state.playlist.len() == 3);

    let exported = directory.path().join("Liste déplacée.m3u8");
    let serialized = riina_core::playlist::format_m3u8(&original.playlist).unwrap();
    std::fs::write(&exported, serialized).unwrap();
    harness
        .send(Command::OpenFiles(vec![exported.to_str().unwrap().into()]))
        .unwrap();
    let reopened = harness.wait(|state| {
        state.generation > original.generation
            && state.phase == Phase::Paused
            && state.playlist.len() == 3
            && state.playlist[0].current
    });
    assert_eq!(reopened.error(), None);
    for index in [0, 2] {
        let path = std::fs::canonicalize(&reopened.playlist[index].filename).unwrap();
        assert_eq!(path, expected);
    }
    assert_ne!(reopened.playlist[0].id, reopened.playlist[2].id);
    assert_eq!(reopened.playlist[1].filename, stream);
}
