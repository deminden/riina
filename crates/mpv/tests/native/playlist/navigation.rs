use super::*;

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
