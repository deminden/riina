use super::*;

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
