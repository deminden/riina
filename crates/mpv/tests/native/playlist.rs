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
    let ids = |state: &Playback| {
        state
            .playlist
            .iter()
            .map(|entry| entry.id)
            .collect::<Vec<_>>()
    };
    let active = entries[0].id;
    let first_order = ids(&opened);
    let reverse_order = [entries[1].id, entries[2].id, active];

    harness
        .send(Command::SortPlaylist(PlaylistSort::FilenameDescending))
        .unwrap();
    let descending = harness.wait(|state| ids(state) == reverse_order);
    assert_eq!(descending.active_playlist_entry, Some(active));
    assert_eq!(descending.generation, opened.generation);
    assert!(descending.paused);
    assert_eq!(descending.playlist[0].filename, paths[1]);
    assert_eq!(descending.playlist[1].filename, paths[2]);

    harness
        .send(Command::SortPlaylist(PlaylistSort::PathAscending))
        .unwrap();
    let ascending = harness.wait(|state| ids(state) == first_order);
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
    let expected = opened
        .playlist
        .iter()
        .rev()
        .map(|entry| entry.id)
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
    assert_eq!(
        edited
            .playlist
            .iter()
            .map(|entry| entry.id)
            .collect::<Vec<_>>(),
        expected
    );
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
#[ignore = "requires provisioned libmpv; verifies media-scoped chapter actions"]
fn chapter_actions_resume_and_only_menu_selection_confirms() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    harness.send(Command::SetPauseWhenOpen(true)).unwrap();
    let fixture = root.join("tests/fixtures/catalog.mkv");
    harness
        .send(Command::Load(fixture.to_string_lossy().into_owned()))
        .unwrap();
    let loaded = harness.wait(|state| state.paused && state.chapters.len() == 2);
    let select = |index, start, notify| Command::ActivateChapter {
        index,
        start,
        notify,
    };
    harness
        .send(select(1, loaded.chapters[1].time + 1.0, true))
        .unwrap();
    harness.send(Command::SubtitleDelay(0.25)).unwrap();
    let stale = harness.wait(|state| (state.subtitle_delay - 0.25).abs() < 0.001);
    assert!(stale.paused);
    assert!(stale.chapter_feedback.is_none());
    assert_eq!(stale.error(), None);

    harness
        .send(select(1, loaded.chapters[1].time, false))
        .unwrap();
    let sidebar = harness.wait(|state| !state.paused && state.current_chapter_index() == Some(1));
    assert!(sidebar.chapter_feedback.is_none());
    harness.send(Command::SetPaused(true)).unwrap();
    harness.wait(|state| state.paused);
    harness
        .send(select(0, loaded.chapters[0].time, true))
        .unwrap();
    let menu = harness.wait(|state| {
        !state.paused
            && state.current_chapter_index() == Some(0)
            && state.chapter_feedback.is_some()
    });
    assert_eq!(
        menu.chapter_feedback.as_ref().unwrap().title.as_ref(),
        "Opening"
    );

    harness
        .send(Command::Load(fixture.to_string_lossy().into_owned()))
        .unwrap();
    let next =
        harness.wait(|state| state.generation > loaded.generation && state.chapters.len() == 2);
    assert!(next.chapter_feedback.is_none());
}

#[test]
#[ignore = "requires provisioned libmpv; verifies relative chapter navigation"]
fn relative_chapter_steps_keep_pause_and_leave_boundaries_to_mpv() {
    let root = fixture_root();
    let harness = Harness::with_options(
        &root,
        vec![
            ("keep-open".into(), "no".into()),
            ("chapter-seek-threshold".into(), "0.4".into()),
        ],
    )
    .unwrap();
    harness.send(Command::SetPauseWhenOpen(true)).unwrap();
    let paths = ["catalog.mkv", "moving-square.avi"].map(|name| {
        root.join("tests/fixtures")
            .join(name)
            .to_string_lossy()
            .into_owned()
    });
    harness.send(Command::OpenPlaylist(paths.into())).unwrap();
    let opened = harness.wait(|state| state.phase == Phase::Paused && state.chapters.len() == 2);
    let commands = harness.player.command_sender();
    let step = |direction| {
        commands
            .send_for_media(opened.generation, Command::AdjustChapter(direction))
            .unwrap();
    };

    step(1);
    let second = harness.wait(|state| state.paused && state.current_chapter_index() == Some(1));
    assert!(second.chapter_feedback.is_none());
    let second_start = opened.chapters[1].time;
    harness
        .send(Command::Seek {
            seconds: second_start + 0.8,
            absolute: true,
        })
        .unwrap();
    harness.wait(|state| state.position.is_some_and(|time| time > second_start + 0.6));
    step(-1);
    let restarted = harness.wait(|state| {
        state.paused
            && state
                .position
                .is_some_and(|time| (time - second_start).abs() < 0.15)
    });
    assert_eq!(restarted.current_chapter_index(), Some(1));
    step(-1);
    harness.wait(|state| state.paused && state.current_chapter_index() == Some(0));
    step(1);
    harness.wait(|state| state.paused && state.current_chapter_index() == Some(1));
    step(1);
    let without_chapters = harness.wait(|state| {
        state.generation > opened.generation
            && state.phase == Phase::Paused
            && state.chapters.is_empty()
    });
    assert_eq!(
        without_chapters.active_playlist_entry,
        Some(opened.playlist[1].id)
    );

    let reply = commands.run_plugin_command(
        Command::AdjustChapter(1),
        Instant::now() + Duration::from_secs(3),
    );
    assert!(
        matches!(reply, Err(riina_mpv::EngineError::Native { .. })),
        "{reply:?}"
    );
    harness.send(Command::SubtitleDelay(0.25)).unwrap();
    let settled = harness.wait(|state| (state.subtitle_delay - 0.25).abs() < 0.001);
    assert_eq!(settled.generation, without_chapters.generation);
    assert!(settled.paused);
    assert!(settled.chapter_feedback.is_none());
    assert_eq!(settled.error(), None);
}

#[test]
#[ignore = "requires provisioned libmpv; checks silent playlist container probing"]
fn playlist_media_probe_reads_duration_and_tags_from_video_and_audio() {
    let root = fixture_root();
    let library = test_library(&root);
    let fixtures = root.join("tests/fixtures");
    let temp = riina_test_support::TempDir::new("playlist-probe").unwrap();
    let write_tagged_fixture = |filename| {
        let path = temp.path().join(filename);
        let mut contents = std::fs::read(fixtures.join(filename)).unwrap();
        assert!(contents.starts_with(b"RIFF"));
        let mut info = b"INFO".to_vec();
        for (tag, value) in [
            (b"INAM", b"Fixture Title\0".as_slice()),
            (b"IART", b"Fixture Artist\0".as_slice()),
        ] {
            info.extend(tag);
            info.extend(u32::try_from(value.len()).unwrap().to_le_bytes());
            info.extend(value);
            if value.len() % 2 != 0 {
                info.push(0);
            }
        }
        let mut list = b"LIST".to_vec();
        list.extend(u32::try_from(info.len()).unwrap().to_le_bytes());
        list.extend(info);
        contents.splice(12..12, list);
        let length = u32::try_from(contents.len() - 8).unwrap();
        contents[4..8].copy_from_slice(&length.to_le_bytes());
        std::fs::write(&path, contents).unwrap();
        path
    };
    let video = write_tagged_fixture("moving-square.avi");
    let audio = write_tagged_fixture("external-tone.wav");
    for (file, minimum_duration) in [(&video, 4.9), (&audio, 0.5)] {
        let info = riina_mpv::read_local_media_info(&library, file, || false).unwrap();
        assert!(
            info.duration
                .is_some_and(|duration| duration > minimum_duration)
        );
        assert_eq!(
            info.tags,
            Some(riina_mpv::LocalMediaTags {
                title: "Fixture Title".into(),
                artist: "Fixture Artist".into(),
            })
        );
    }
    assert!(
        riina_mpv::read_local_media_info(&library, &fixtures.join("moving-square.avi"), || false)
            .is_some_and(|info| info.tags.is_none() && info.duration.is_some())
    );
    assert_eq!(
        riina_mpv::read_local_media_info(&library, &video, || true),
        None
    );
    assert_eq!(
        riina_mpv::read_local_media_info(&library, &fixtures.join("missing.avi"), || false),
        None
    );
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
    let moved = harness.wait(|state| {
        state
            .playlist
            .iter()
            .map(|entry| entry.id)
            .eq([inserted_id, ids[1], ids[0], ids[2]])
    });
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
    let queued = harness.wait(|state| {
        state
            .playlist
            .iter()
            .map(|entry| entry.id)
            .eq([ids[1], ids[0], inserted_id, ids[2]])
    });
    assert_eq!(queued.generation, loaded.generation);
    assert!(queued.paused && queued.playlist[1].current);

    harness
        .send(Command::MovePlaylistIdsBefore {
            ids: vec![ids[2], ids[1]],
            before_id: Some(inserted_id),
        })
        .unwrap();
    let dropped = harness.wait(|state| {
        state
            .playlist
            .iter()
            .map(|entry| entry.id)
            .eq([ids[0], ids[1], ids[2], inserted_id])
    });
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
#[ignore = "requires provisioned libmpv; verifies Play restarts media after EOF"]
fn play_restarts_media_after_end_of_file() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();

    harness
        .send(Command::Load(
            root.join("tests/fixtures/catalog.mkv")
                .to_string_lossy()
                .into_owned(),
        ))
        .unwrap();
    let ended = harness.wait(|state| state.phase == Phase::Ended);
    assert!(!ended.ended_idle());
    assert!(
        ended.video.is_some(),
        "keep-open-on-file-end must retain the final video presentation"
    );
    assert!(
        ended.playlist.iter().any(|entry| entry.current),
        "the ended media must remain the current playlist item"
    );

    harness.send(Command::TogglePause).unwrap();
    let restarted = harness.wait(|state| {
        state.phase == Phase::Playing && !state.paused && state.position.is_some_and(|p| p < 1.0)
    });
    assert_eq!(restarted.error(), None);
}

#[test]
#[ignore = "requires provisioned libmpv; observes the last playlist item becoming idle"]
fn playlist_end_finalization_ignores_an_older_file_and_clears_the_exhausted_queue() {
    let root = fixture_root();
    let harness = Harness::with_options(&root, vec![("speed".into(), "4".into())]).unwrap();
    let clip = |name: &str| {
        root.join("tests/fixtures")
            .join(name)
            .to_string_lossy()
            .into_owned()
    };
    harness
        .send(Command::SetPlaybackEndPolicy {
            keep_open_on_file_end: false,
            playlist_auto_play_next: true,
        })
        .unwrap();
    harness
        .send(Command::OpenPlaylist(vec![
            clip("catalog.mkv"),
            clip("moving-square.avi"),
        ]))
        .unwrap();
    let first = harness.wait(|state| state.phase == Phase::Playing);
    let last = harness.wait(|state| state.ended_idle());
    assert!(last.generation > first.generation);
    assert_eq!(last.playlist.len(), 2);

    let commands = harness.player.command_sender();
    commands.finalize_idle_media(first.generation, 7).unwrap();
    harness.send(Command::SetMuted(true)).unwrap();
    let unchanged = harness.wait(|state| state.muted);
    assert!(unchanged.ended_idle());
    assert_eq!(unchanged.stopped_by, None);

    commands.finalize_idle_media(last.generation, 8).unwrap();
    let stopped = harness.wait(|state| state.confirmed_stop(8));
    assert_eq!(stopped.generation, last.generation);
    assert_eq!(stopped.error(), None);
}

#[test]
#[ignore = "requires provisioned libmpv; checks playback at both playlist boundaries"]
fn manual_playlist_steps_follow_first_and_last_entry_rules() {
    use riina_core::LoopMode;

    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let paths = ["catalog.mkv", "moving-square.avi"].map(|name| {
        root.join("tests/fixtures")
            .join(name)
            .to_string_lossy()
            .into_owned()
    });
    harness.send(Command::SetPauseWhenOpen(true)).unwrap();
    harness.send(Command::OpenPlaylist(paths.into())).unwrap();
    let opened = harness.wait(|state| state.phase == Phase::Paused && state.playlist.len() == 2);
    let first = opened.playlist[0].id;
    let last = opened.playlist[1].id;

    harness
        .send(Command::SetLoopMode(LoopMode::Playlist))
        .unwrap();
    harness.wait(|state| state.loop_mode() == LoopMode::Playlist);
    harness
        .send(Command::Seek {
            seconds: 1.0,
            absolute: true,
        })
        .unwrap();
    let offset = harness.wait(|state| {
        state.completed_seeks > opened.completed_seeks
            && state
                .position
                .is_some_and(|position| (0.9..1.1).contains(&position))
    });
    harness.send(Command::PlaylistPrevious).unwrap();
    let rewound = harness.wait(|state| {
        state.completed_seeks > offset.completed_seeks
            && state.position.is_some_and(|time| time < 0.1)
    });
    assert_eq!(rewound.generation, opened.generation);
    assert_eq!(rewound.active_playlist_entry, Some(first));
    assert!(rewound.paused);

    harness.send(Command::SetLoopMode(LoopMode::Off)).unwrap();
    harness.wait(|state| state.loop_mode() == LoopMode::Off);
    harness.send(Command::PlaylistNext).unwrap();
    let at_end = harness
        .wait(|state| state.phase == Phase::Paused && state.active_playlist_entry == Some(last));
    harness.send(Command::SetPaused(false)).unwrap();
    harness.wait(|state| {
        state.phase == Phase::Playing && state.position.is_some_and(|time| time > 0.2)
    });

    let reply = harness.player.command_sender().run_plugin_command(
        Command::PlaylistNext,
        Instant::now() + Duration::from_secs(3),
    );
    assert!(
        matches!(reply, Err(riina_mpv::EngineError::Native { .. })),
        "{reply:?}"
    );
    harness.send(Command::SubtitleDelay(0.25)).unwrap();
    let settled = harness.wait(|state| state.paused && (state.subtitle_delay - 0.25).abs() < 0.001);
    assert_eq!(settled.generation, at_end.generation);
    assert_eq!(settled.active_playlist_entry, Some(last));
    assert_eq!(settled.error(), None);

    harness
        .send(Command::SetLoopMode(LoopMode::Playlist))
        .unwrap();
    harness.wait(|state| state.loop_mode() == LoopMode::Playlist);
    harness.send(Command::PlaylistNext).unwrap();
    let wrapped = harness
        .wait(|state| state.phase == Phase::Paused && state.active_playlist_entry == Some(first));
    assert!(wrapped.generation > at_end.generation);
    assert_eq!(wrapped.error(), None);
}

#[test]
#[ignore = "requires provisioned libmpv; verifies desktop skip pause and boundaries"]
fn desktop_playlist_steps_preserve_pause_and_follow_repeat() {
    use riina_core::{FileFeedback, LoopMode, playlist::Direction};

    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let paths = ["catalog.mkv", "moving-square.avi"].map(|name| {
        root.join("tests/fixtures")
            .join(name)
            .to_string_lossy()
            .into_owned()
    });
    let send = |command| harness.send(command).unwrap();
    let step = |direction| send(Command::StepPlaylistPreservingPause(direction));
    send(Command::SetPauseWhenOpen(true));
    send(Command::OpenPlaylist(paths.into()));
    let opened = harness.wait(|state| state.phase == Phase::Paused && state.playlist.len() == 2);
    let first = opened.playlist[0].id;
    let last = opened.playlist[1].id;

    send(Command::SetPauseWhenOpen(false));
    step(Direction::Next);
    harness.wait(|state| {
        state.paused
            && state.active_playlist_entry == Some(last)
            && matches!(state.file_feedback, FileFeedback::Restarted(_))
    });

    send(Command::SetPauseWhenOpen(true));
    send(Command::SetPaused(false));
    harness.wait(|state| state.phase == Phase::Playing);
    step(Direction::Previous);
    let back = harness.wait(|state| {
        !state.paused
            && state.active_playlist_entry == Some(first)
            && state.position.is_some_and(|time| time > 0.15)
    });

    step(Direction::Previous);
    send(Command::SubtitleDelay(0.25));
    let at_boundary = harness.wait(|state| (state.subtitle_delay - 0.25).abs() < 0.001);
    assert!(!at_boundary.paused);
    assert_eq!(at_boundary.generation, back.generation);

    send(Command::SetPaused(true));
    send(Command::SetLoopMode(LoopMode::Playlist));
    harness.wait(|state| state.paused && state.loop_mode() == LoopMode::Playlist);
    step(Direction::Previous);
    let wrapped = harness.wait(|state| {
        state.paused
            && state.active_playlist_entry == Some(last)
            && matches!(state.file_feedback, FileFeedback::Restarted(_))
    });
    assert!(wrapped.generation > at_boundary.generation);
}

#[test]
#[ignore = "requires provisioned libmpv; verifies playlist continuation and a failed final open"]
fn failed_playlist_opens_skip_to_playable_media_and_finalize_only_when_idle() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let fixture = |name: &str| {
        root.join("tests/fixtures")
            .join(name)
            .to_string_lossy()
            .into_owned()
    };
    let missing = fixture("unavailable-file.mkv");
    harness
        .send(Command::OpenPlaylist(vec![
            missing.clone(),
            fixture("catalog.mkv"),
        ]))
        .unwrap();
    let playing = harness.wait(|state| {
        state.generation >= 2 && !state.paused && state.position.is_some_and(|time| time > 0.1)
    });
    assert_eq!(playing.error(), None);

    harness.send(Command::SetPauseWhenOpen(true)).unwrap();
    harness
        .send(Command::OpenPlaylist(vec![
            missing.clone(),
            fixture("catalog.mkv"),
            missing,
        ]))
        .unwrap();
    let playable = harness
        .wait(|state| state.generation > playing.generation + 1 && state.phase == Phase::Paused);
    assert_eq!(playable.error(), None);
    assert!(!playable.idle_for_finalization());
    harness.send(Command::PlaylistNext).unwrap();
    let failed = harness
        .wait(|state| state.generation > playable.generation && state.idle_for_finalization());
    assert_eq!(failed.phase, Phase::Failed);
    assert_eq!(
        failed.file_feedback,
        riina_core::FileFeedback::OpenFailed {
            stream_attempt: None
        }
    );
    let commands = harness.player.command_sender();
    commands.finalize_idle_media(failed.generation, 9).unwrap();
    let stopped = harness.wait(|state| state.confirmed_stop(9));
    assert_eq!(stopped.generation, failed.generation);
    assert_eq!(stopped.file_feedback, failed.file_feedback);
}

#[test]
#[ignore = "requires provisioned libmpv; checks native Stop and the queue retention flag"]
fn native_stop_closes_only_the_current_idle_media_and_respects_the_retained_queue() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let clip = |name: &str| {
        root.join("tests/fixtures")
            .join(name)
            .to_string_lossy()
            .into_owned()
    };
    let first = clip("catalog.mkv");
    let second = clip("moving-square.avi");
    harness.send(Command::SetPauseWhenOpen(true)).unwrap();
    harness
        .send(Command::OpenPlaylist(vec![first.clone(), second]))
        .unwrap();
    let first_playing =
        harness.wait(|state| state.phase == Phase::Paused && state.playlist.len() == 2);
    harness.send(Command::PlaylistNext).unwrap();
    let second_playing = harness
        .wait(|state| state.generation > first_playing.generation && state.phase == Phase::Paused);
    assert!(!second_playing.idle_for_finalization());
    harness.send(Command::SetPlaylistShuffle(true)).unwrap();
    harness.wait(|state| state.playlist_shuffled);

    let keep = riina_core::PluginMpvCommand::new("stop", vec!["keep-playlist".into()]).unwrap();
    harness.send(Command::PluginMpv(keep)).unwrap();
    let idle = harness.wait(|state| state.stopped_idle_by_engine());
    assert_eq!(idle.generation, second_playing.generation);
    assert_eq!(idle.playlist.len(), 2);
    assert!(idle.playlist_shuffled);
    assert_eq!(idle.stopped_by, None);
    let commands = harness.player.command_sender();
    commands
        .finalize_idle_media(first_playing.generation, 10)
        .unwrap();
    harness.send(Command::SetMuted(true)).unwrap();
    assert_eq!(harness.wait(|state| state.muted).stopped_by, None);
    commands.finalize_idle_media(idle.generation, 11).unwrap();
    let retained = harness.wait(|state| state.confirmed_stop(11));
    assert_eq!(retained.playlist.len(), 2);
    assert!(!retained.idle_for_finalization());

    harness.send(Command::Stop(Some(12))).unwrap();
    let cleared = harness.wait(|state| state.confirmed_stop(12));
    assert!(!cleared.playlist_shuffled);
    assert!(cleared.playlist.is_empty());
    harness.send(Command::Load(first)).unwrap();
    let replacement =
        harness.wait(|state| state.generation > idle.generation && state.phase == Phase::Paused);
    harness.send(Command::Stop(None)).unwrap();
    let idle = harness.wait(|state| state.stopped_idle_by_engine() && state.playlist.is_empty());
    assert_eq!(idle.generation, replacement.generation);
    commands.finalize_idle_media(idle.generation, 13).unwrap();
    harness.wait(|state| state.confirmed_stop(13));
}

#[test]
#[ignore = "requires provisioned libmpv; verifies file repeat playback and independent playlist repeat"]
fn file_repeat_wraps_and_preserves_playlist_repeat() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    harness
        .send(Command::Load(
            root.join("tests/fixtures/catalog.mkv")
                .to_string_lossy()
                .into_owned(),
        ))
        .unwrap();
    harness.wait(|state| state.phase == Phase::Playing && state.position.is_some_and(|p| p > 0.1));
    harness.send(Command::TogglePause).unwrap();
    let paused = harness.wait(|state| state.paused);
    harness.send(Command::CycleLoop).unwrap();
    harness.wait(|state| state.loop_file.as_deref() == Some("inf"));
    harness.send(Command::CycleLoop).unwrap();
    let playlist_repeat = harness.wait(|state| {
        state.loop_file.as_deref() == Some("no") && state.loop_playlist.as_deref() == Some("inf")
    });
    assert!(playlist_repeat.paused);
    harness.send(Command::ToggleFileLoop).unwrap();
    let both = harness.wait(|state| {
        state.loop_file.as_deref() == Some("inf") && state.loop_playlist.as_deref() == Some("inf")
    });
    assert!(both.paused);
    assert_eq!(both.loop_mode(), riina_core::LoopMode::File);
    harness
        .send(Command::Seek {
            seconds: 4.8,
            absolute: true,
        })
        .unwrap();
    let near_end = harness.wait(|state| {
        state.paused
            && !state.seeking
            && state.completed_seeks > paused.completed_seeks
            && state.position.is_some_and(|p| (4.75..4.95).contains(&p))
    });
    harness.send(Command::TogglePause).unwrap();
    let wrapped = harness.wait(|state| {
        !state.paused
            && state.phase == Phase::Playing
            && state.position.is_some_and(|p| p < 0.5)
            && state.generation == near_end.generation
    });
    assert_eq!(wrapped.error(), None);
    assert_eq!(wrapped.loop_file.as_deref(), Some("inf"));
    assert_eq!(wrapped.loop_playlist.as_deref(), Some("inf"));
    harness.send(Command::TogglePause).unwrap();
    harness.wait(|state| state.paused);
    harness.send(Command::ToggleFileLoop).unwrap();
    let file_off = harness.wait(|state| {
        state.loop_file.as_deref() == Some("no") && state.loop_playlist.as_deref() == Some("inf")
    });
    assert!(file_off.paused);
    assert_eq!(file_off.loop_mode(), riina_core::LoopMode::Playlist);
    assert_eq!(file_off.error(), None);
    harness.send(Command::CycleLoop).unwrap();
    harness.wait(|state| state.loop_mode() == riina_core::LoopMode::Off);
    harness.send(Command::ToggleFileLoop).unwrap();
    let file_only = harness.wait(|state| {
        state.loop_file.as_deref() == Some("inf") && state.loop_playlist.as_deref() == Some("no")
    });
    assert!(file_only.paused);
    harness.send(Command::ToggleFileLoop).unwrap();
    let all_off = harness.wait(|state| {
        state.loop_file.as_deref() == Some("no") && state.loop_playlist.as_deref() == Some("no")
    });
    assert!(all_off.paused);
    assert_eq!(all_off.error(), None);

    // The menu toggles the effective mode. A profile shortcut still owns the
    // raw file-repeat property and can reveal the saved playlist repeat again.
    use riina_core::LoopMode;
    harness
        .send(Command::MpvInputAction("set loop-playlist 2".into()))
        .unwrap();
    harness.wait(|state| {
        state.loop_playlist.as_deref() == Some("2") && state.loop_mode() == LoopMode::Playlist
    });
    harness
        .send(Command::ToggleLoopMode(LoopMode::File))
        .unwrap();
    harness.wait(|state| {
        state.loop_mode() == LoopMode::File && state.loop_playlist.as_deref() == Some("2")
    });
    harness
        .send(Command::ToggleLoopMode(LoopMode::File))
        .unwrap();
    harness.wait(|state| {
        state.loop_mode() == LoopMode::Off && state.loop_playlist.as_deref() == Some("no")
    });
    harness
        .send(Command::ToggleLoopMode(LoopMode::Playlist))
        .unwrap();
    harness.wait(|state| {
        state.loop_mode() == LoopMode::Playlist && state.loop_playlist.as_deref() == Some("inf")
    });
    harness
        .send(Command::ToggleLoopMode(LoopMode::Playlist))
        .unwrap();
    let off = harness.wait(|state| state.loop_mode() == LoopMode::Off);
    assert!(off.paused);
    assert_eq!(off.error(), None);

    // Queue both clicks before waiting for either property observation.
    harness.send(Command::CycleLoop).unwrap();
    harness.send(Command::CycleLoop).unwrap();
    let cycled = harness.wait(|state| {
        state.loop_file.as_deref() == Some("no") && state.loop_playlist.as_deref() == Some("inf")
    });
    assert!(cycled.paused);
    assert_eq!(cycled.generation, off.generation);

    harness
        .send(Command::MpvInputAction("set loop-playlist force".into()))
        .unwrap();
    harness
        .send(Command::ToggleLoopMode(LoopMode::File))
        .unwrap();
    let forced = harness.wait(|state| {
        state.loop_file.as_deref() == Some("inf") && state.loop_playlist.as_deref() == Some("force")
    });
    assert_eq!(forced.loop_mode(), LoopMode::File);

    harness.send(Command::CycleLoop).unwrap();
    harness
        .send(Command::ToggleLoopMode(LoopMode::Playlist))
        .unwrap();
    let sender = harness.player.command_sender();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    assert_eq!(
        sender
            .read_mpv_property(
                "loop-playlist",
                riina_mpv::MpvPropertyFormat::Text,
                deadline
            )
            .unwrap(),
        "no"
    );
    sender
        .write_mpv_property("options/loop-file", "2".into(), deadline)
        .unwrap();
    sender
        .run_plugin_command(Command::ToggleLoopMode(LoopMode::File), deadline)
        .unwrap();
    assert_eq!(
        sender
            .read_mpv_property("loop-file", riina_mpv::MpvPropertyFormat::Text, deadline)
            .unwrap(),
        "no"
    );
    let finished = harness.wait(|state| state.loop_mode() == LoopMode::Off);
    assert_eq!(finished.generation, off.generation);
    assert!(finished.paused);
    assert_eq!(finished.error(), None);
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
#[ignore = "requires provisioned libmpv; checks startup playlist order"]
fn shuffled_open_starts_at_the_first_shuffled_entry_and_keeps_pause() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let fixture = |name| {
        root.join("tests/fixtures")
            .join(name)
            .to_str()
            .unwrap()
            .trim_start_matches(r"\\?\")
            .to_owned()
    };
    let mut paths = ["moving-square.avi", "catalog.mkv", "external-tone.wav"].map(fixture);
    harness.send(Command::SetPauseWhenOpen(true)).unwrap();
    harness
        .send(Command::OpenShuffledPlaylist(paths.to_vec()))
        .unwrap();
    let opened = harness.wait(|state| {
        state.phase == Phase::Paused
            && state.playlist_shuffled
            && state.playlist.len() == paths.len()
            && state.playlist[0].current
    });
    assert!(opened.explicit_playlist);
    assert_eq!(opened.error(), None);
    let mut observed = opened
        .playlist
        .iter()
        .map(|entry| entry.filename.clone())
        .collect::<Vec<_>>();
    observed.sort_unstable();
    paths.sort_unstable();
    assert_eq!(observed, paths);
}

#[test]
#[ignore = "requires provisioned libmpv; checks one-shot shuffle across a playlist redirect"]
fn shuffled_playlist_file_restores_order_without_shuffling_a_later_open()
-> Result<(), riina_mpv::EngineError> {
    use riina_mpv::MpvPropertyFormat;
    use riina_test_support::TempDir;

    let root = fixture_root();
    let directory = TempDir::new("shuffled-playlist-file").unwrap();
    let names = ["B café.mkv", "A.mov", "C.mkv", "B café.mkv"];
    for name in &names[..3] {
        std::fs::copy(
            root.join("tests/fixtures/catalog.mkv"),
            directory.path().join(name),
        )
        .unwrap();
    }
    let manifest = directory.path().join("Ordre.m3u8");
    std::fs::write(&manifest, format!("#EXTM3U\n{}\n", names.join("\n"))).unwrap();
    let manifest = manifest.to_str().unwrap().to_owned();

    let harness = Harness::start(&root)?;
    let commands = harness.player.command_sender();
    let (send, receive) = mpsc::channel();
    let timeout = Duration::from_secs(5);
    let deadline = || Instant::now() + timeout;
    let _hook = commands.register_mpv_hook("on_load", 0, deadline(), move |next| {
        _ = send.send(next);
    })?;
    harness.send(Command::SetPauseWhenOpen(true))?;
    harness.send(Command::OpenShuffledPlaylist(vec![manifest.clone()]))?;
    for _ in 0..2 {
        let continuation = receive.recv_timeout(timeout).unwrap();
        let shuffle = commands.read_mpv_property("shuffle", MpvPropertyFormat::Flag, deadline())?;
        continuation.finish();
        assert_eq!(shuffle, false);
    }
    let opened = harness.wait(|state| {
        state.phase == Phase::Paused
            && state.playlist_shuffled
            && state.playlist.len() == names.len()
    });
    assert!(opened.explicit_playlist);
    assert!(opened.playlist[0].current);
    assert_eq!(opened.error(), None);

    let in_manifest_order = |state: &Playback| {
        state
            .playlist
            .iter()
            .map(|entry| {
                std::path::Path::new(&entry.filename)
                    .file_name()
                    .and_then(std::ffi::OsStr::to_str)
            })
            .eq(names.into_iter().map(Some))
    };
    harness.send(Command::SetPlaylistShuffle(false))?;
    let restored = harness.wait(|state| !state.playlist_shuffled && in_manifest_order(state));
    assert_eq!(restored.active_playlist_entry, opened.active_playlist_entry);
    assert_eq!(restored.generation, opened.generation);

    harness.send(Command::SetPauseWhenOpen(false))?;
    harness.send(Command::OpenFiles(vec![manifest]))?;
    for _ in 0..2 {
        receive.recv_timeout(timeout).unwrap().finish();
    }
    let reopened = harness.wait(|state| {
        state.generation > restored.generation
            && matches!(state.file_feedback, riina_core::FileFeedback::Restarted(_))
            && !state.paused
            && !state.playlist_shuffled
            && in_manifest_order(state)
    });
    assert!(reopened.playlist[0].current);
    assert_eq!(reopened.error(), None);
    Ok(())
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

#[test]
#[ignore = "requires provisioned libmpv; verifies shuffle across native queue edits"]
fn shuffle_follows_successful_queue_edits_and_survives_navigation() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let fixture = |name: &str| {
        root.join("tests/fixtures")
            .join(name)
            .to_string_lossy()
            .into_owned()
    };
    let current = fixture("catalog.mkv");
    let sibling = fixture("track-languages.mkv");
    let ids = |state: &Playback| {
        state
            .playlist
            .iter()
            .map(|entry| entry.id)
            .collect::<Vec<_>>()
    };
    let wait_for_shuffle = || {
        let accepted = harness.wait(|state| state.playlist_shuffled);
        // The native reply and playlist observation can arrive separately.
        // Compare with mpv's actual order, which can match the original.
        let playlist = harness
            .player
            .command_sender()
            .read_mpv_property(
                "playlist",
                riina_mpv::MpvPropertyFormat::Node,
                std::time::Instant::now() + std::time::Duration::from_secs(2),
            )
            .unwrap();
        let expected = playlist
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["id"].as_i64().unwrap())
            .collect::<Vec<_>>();
        if ids(&accepted) == expected {
            accepted
        } else {
            harness.wait(|state| state.playlist_shuffled && ids(state) == expected)
        }
    };
    harness.send(Command::SetPauseWhenOpen(true)).unwrap();
    harness.send(Command::Load(current.clone())).unwrap();
    harness.wait(|state| state.phase == Phase::Paused && state.folder_discovery_allowed);
    harness
        .send(Command::AppendFiles(vec![
            fixture("moving-square.avi"),
            fixture("external-tone.wav"),
        ]))
        .unwrap();
    let original = harness.wait(|state| state.playlist.len() == 3);

    harness.send(Command::TogglePlaylistShuffle).unwrap();
    harness.send(Command::TogglePlaylistShuffle).unwrap();
    harness.send(Command::SubtitleDelay(0.25)).unwrap();
    let original_ids = ids(&original);
    // The delay and shuffle replies can arrive before libmpv publishes the restored playlist.
    harness.wait(|state| {
        (state.subtitle_delay - 0.25).abs() < 0.001
            && !state.playlist_shuffled
            && state
                .playlist
                .iter()
                .map(|entry| entry.id)
                .eq(original_ids.iter().copied())
    });

    // A native shortcut uses the same queue as the sidebar and desktop control.
    harness
        .send(Command::MpvInputAction("no-osd playlist-shuffle".into()))
        .unwrap();
    let shuffled = wait_for_shuffle();
    assert_eq!(
        shuffled.active_playlist_entry,
        original.active_playlist_entry
    );
    let reject = riina_core::PluginMpvCommand::new("playlist-remove", vec!["99".into()]).unwrap();
    harness.send(Command::PluginMpv(reject)).unwrap();
    let rejected = harness.wait(|state| state.error().is_some());
    assert!(rejected.playlist_shuffled);
    assert_eq!(ids(&rejected), ids(&shuffled));

    harness
        .send(Command::InsertPlaylistFilesAroundCurrent {
            before: Vec::new(),
            after: vec![sibling],
        })
        .unwrap();
    let edited = harness.wait(|state| state.playlist.len() == 4 && !state.playlist_shuffled);
    let prior_ids = ids(&shuffled);
    assert_eq!(
        ids(&edited)
            .into_iter()
            .filter(|id| prior_ids.contains(id))
            .collect::<Vec<_>>(),
        prior_ids
    );
    harness.send(Command::TogglePlaylistShuffle).unwrap();
    let reshuffled = wait_for_shuffle();
    let next = reshuffled
        .playlist
        .iter()
        .find(|entry| Some(entry.id) != reshuffled.active_playlist_entry)
        .unwrap()
        .id;
    harness.send(Command::SelectPlaylistId(next)).unwrap();
    let selected = harness
        .wait(|state| state.active_playlist_entry == Some(next) && state.phase == Phase::Paused);
    assert!(selected.playlist_shuffled);

    harness.send(Command::Load(current)).unwrap();
    let replaced = harness.wait(|state| state.phase == Phase::Paused && state.playlist.len() == 1);
    assert!(!replaced.playlist_shuffled);
}

#[test]
#[ignore = "requires provisioned libmpv; exercises real catalog workflows"]
#[expect(
    clippy::too_many_lines,
    reason = "decomposition tracked in docs/review"
)]
fn chapters_external_tracks_and_playlist_editing() {
    let root = fixture_root();
    let fixture = |name: &str| {
        root.join("tests/fixtures")
            .join(name)
            .to_str()
            .unwrap()
            .to_owned()
    };
    let harness = Harness::start(&root).unwrap();
    harness.send(Command::Load(fixture("catalog.mkv"))).unwrap();
    let loaded = harness.wait(|state| state.phase == Phase::Playing && state.chapters.len() == 2);
    assert_eq!(loaded.chapters[0].title.as_deref(), Some("Opening"));
    assert_eq!(loaded.chapters[1].title.as_deref(), Some("Moving square"));
    assert!((loaded.chapters[1].time - 2.0).abs() < 0.001);
    harness.send(Command::TogglePause).unwrap();
    harness.wait(|state| state.phase == Phase::Paused);
    let temp = riina_test_support::TempDir::new("native-subtitle-reload").unwrap();
    let subtitle = temp.path().join("updated captions.srt");
    let original = std::fs::read_to_string(fixture("manual-captions.srt")).unwrap();
    std::fs::write(&subtitle, &original).unwrap();
    let subtitle_path = subtitle.to_str().unwrap();
    harness
        .send(Command::AddSubtitle(subtitle_path.into()))
        .unwrap();
    let subs = harness.wait(|state| {
        state
            .tracks
            .iter()
            .any(|track| track.kind == TrackKind::Sub && track.external && track.selected)
    });
    let sub_count = subs
        .tracks
        .iter()
        .filter(|track| track.kind == TrackKind::Sub)
        .count();
    harness
        .send(Command::Seek {
            seconds: 0.5,
            absolute: true,
        })
        .unwrap();
    harness.wait(|state| {
        state
            .subtitle_text
            .as_deref()
            .is_some_and(|text| text.contains("café") && text.contains("Привет"))
    });
    let replacement = "Reloaded from disk — café";
    let changed = original.replace("wiina subtitle: café — Привет", replacement);
    assert_ne!(original, changed);
    std::fs::write(&subtitle, changed).unwrap();
    harness
        .send(Command::AddSubtitle(subtitle_path.into()))
        .unwrap();
    // Re-enter the cue to distinguish a reload from the old displayed text.
    harness.send(Command::SubtitleDelay(0.25)).unwrap();
    harness
        .send(Command::Seek {
            seconds: 0.65,
            absolute: true,
        })
        .unwrap();
    let reloaded_subs = harness.wait(|state| {
        (state.subtitle_delay - 0.25).abs() < 0.001
            && state.paused
            && state
                .subtitle_text
                .as_deref()
                .is_some_and(|text| text.contains(replacement))
            && state
                .tracks
                .iter()
                .any(|track| track.kind == TrackKind::Sub && track.external && track.selected)
    });
    assert_eq!(
        reloaded_subs
            .tracks
            .iter()
            .filter(|track| track.kind == TrackKind::Sub)
            .count(),
        sub_count,
        "Reloaded subtitle catalog: {:?}; original catalog: {:?}; requested path: {}",
        reloaded_subs.tracks,
        subs.tracks,
        subtitle_path
    );
    harness.send(Command::ToggleSubtitleVisibility).unwrap();
    harness.wait(|state| !state.subtitle_visible);
    harness.send(Command::ToggleSubtitleVisibility).unwrap();
    harness.wait(|state| state.subtitle_visible);
    harness
        .send(Command::AddAudio(fixture("external-tone.wav")))
        .unwrap();
    harness.wait(|state| {
        state
            .tracks
            .iter()
            .any(|track| track.kind == TrackKind::Audio && track.external && track.selected)
    });
    harness.send(Command::AudioDelay(-0.2)).unwrap();
    harness.wait(|state| (state.audio_delay + 0.2).abs() < 0.001);
    // Native relative changes must accumulate even when no UI snapshots are
    // consumed between commands, and must leave the playback clock paused.
    for _ in 0..12 {
        harness.send(Command::AdjustAudioDelay(0.1)).unwrap();
    }
    let delayed = harness.wait(|state| (state.audio_delay - 1.0).abs() < 0.001);
    assert!(delayed.paused);
    assert_eq!(delayed.error(), None);
    for _ in 0..2 {
        harness.send(Command::AdjustAudioDelay(-0.5)).unwrap();
    }
    let restored = harness.wait(|state| state.audio_delay.abs() < 0.001);
    assert!(restored.paused);
    harness.send(Command::AdjustAudioDelay(-0.1)).unwrap();
    harness.wait(|state| (state.audio_delay + 0.1).abs() < 0.001);
    harness.send(Command::AudioDelay(0.0)).unwrap();
    let reset = harness.wait(|state| state.audio_delay.abs() < 0.001);
    assert!(reset.paused);
    assert_eq!(reset.error(), None);
    harness.send(Command::SelectChapter(1)).unwrap();
    let selected_chapter = harness.wait(|state| {
        !state.paused
            && state
                .position
                .is_some_and(|position| (2.0..2.5).contains(&position))
    });
    harness.send(Command::TogglePause).unwrap();
    harness.wait(|state| state.phase == Phase::Paused);
    harness.send(Command::AdjustChapter(-1)).unwrap();
    let previous_chapter = harness.wait(|state| {
        state.paused
            && !state.seeking
            && state.completed_seeks > selected_chapter.completed_seeks
            && state.position.is_some_and(|p| p < 0.1)
    });
    assert_eq!(previous_chapter.error(), None);
    harness.send(Command::AdjustChapter(1)).unwrap();
    let next_chapter = harness.wait(|state| {
        state.paused
            && !state.seeking
            && state.completed_seeks > previous_chapter.completed_seeks
            && state.position.is_some_and(|p| (p - 2.0).abs() < 0.05)
    });
    assert_eq!(next_chapter.error(), None);
    harness.send(Command::AdjustChapter(-1)).unwrap();
    let first_chapter = harness.wait(|state| {
        state.paused
            && !state.seeking
            && state.completed_seeks > next_chapter.completed_seeks
            && state.position.is_some_and(|p| p < 0.1)
    });
    harness
        .send(Command::Seek {
            seconds: 0.5,
            absolute: true,
        })
        .unwrap();
    let inside_first = harness.wait(|state| {
        state.paused
            && !state.seeking
            && state.completed_seeks > first_chapter.completed_seeks
            && state.position.is_some_and(|p| (p - 0.5).abs() < 0.05)
    });
    harness.send(Command::AdjustChapter(-1)).unwrap();
    let boundary = harness.wait(|state| {
        state.paused
            && !state.seeking
            && state.completed_seeks > inside_first.completed_seeks
            && state.position.is_some_and(|p| p < 0.1)
    });
    assert_eq!(boundary.generation, loaded.generation);
    assert_eq!(boundary.error(), None);
    harness
        .send(Command::AppendFiles(vec![
            fixture("moving-square.avi"),
            fixture("external-tone.wav"),
        ]))
        .unwrap();
    let appended = harness.wait(|state| state.playlist.len() == 3);
    assert_eq!(
        appended.generation, loaded.generation,
        "Appending must not replace playback"
    );
    let avi_id = appended.playlist[1].id;
    let wav_id = appended.playlist[2].id;
    harness
        .send(Command::AppendFiles(vec![fixture("external-tone.wav")]))
        .unwrap();
    let expanded = harness.wait(|state| state.playlist.len() == 4);
    let trailing_wav_id = expanded.playlist[3].id;
    harness
        .send(Command::MovePlaylistId {
            id: wav_id,
            direction: -1,
        })
        .unwrap();
    harness.wait(|state| state.playlist.len() == 4 && state.playlist[2].id == avi_id);
    harness
        .send(Command::MovePlaylistId {
            id: wav_id,
            direction: 1,
        })
        .unwrap();
    harness.wait(|state| state.playlist.len() == 4 && state.playlist[1].id == avi_id);
    harness
        .send(Command::MovePlaylistId {
            id: wav_id,
            direction: -1,
        })
        .unwrap();
    harness.wait(|state| state.playlist.len() == 4 && state.playlist[2].id == avi_id);
    harness
        .send(Command::RemovePlaylistIds(vec![trailing_wav_id, wav_id]))
        .unwrap();
    harness.wait(|state| state.playlist.len() == 2 && state.playlist[1].id == avi_id);
    harness.send(Command::SelectPlaylistId(avi_id)).unwrap();
    let advanced = harness.wait(|state| {
        state.generation > loaded.generation
            && state.phase == Phase::Playing
            && !state.paused
            && state
                .playlist
                .iter()
                .any(|entry| entry.id == avi_id && entry.current)
    });
    harness.send(Command::SelectPlaylistEntry(1)).unwrap();
    let same_entry = harness.wait(|state| {
        state.generation > advanced.generation && state.phase == Phase::Playing && !state.paused
    });
    assert!(same_entry.position.is_some_and(|position| position < 1.0));
    harness.send(Command::CycleLoop).unwrap();
    harness.wait(|state| state.loop_mode() == riina_core::LoopMode::File);
    harness.send(Command::CycleLoop).unwrap();
    harness.wait(|state| state.loop_mode() == riina_core::LoopMode::Playlist);
    harness.send(Command::CycleLoop).unwrap();
    harness.wait(|state| state.loop_mode() == riina_core::LoopMode::Off);
    harness.send(Command::ClearPlaylist).unwrap();
    let cleared = harness.wait(|state| state.playlist.len() == 1);
    assert_eq!(
        cleared.playlist[0].id, avi_id,
        "Clear keeps the playing entry, as in IINA"
    );
    assert!(
        cleared.error().is_none(),
        "Unexpected native error: {:?}",
        cleared.error()
    );
    drop(harness);
}
