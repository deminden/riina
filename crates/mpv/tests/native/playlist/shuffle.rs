use super::*;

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
        if entry_ids(&accepted).eq(expected.iter().copied()) {
            accepted
        } else {
            harness.wait(|state| {
                state.playlist_shuffled && entry_ids(state).eq(expected.iter().copied())
            })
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
    let original_ids = entry_ids(&original).collect::<Vec<_>>();
    // The delay and shuffle replies can arrive before libmpv publishes the restored playlist.
    harness.wait(|state| {
        (state.subtitle_delay - 0.25).abs() < 0.001
            && !state.playlist_shuffled
            && entry_ids(state).eq(original_ids.iter().copied())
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
    assert_eq!(
        entry_ids(&rejected).collect::<Vec<_>>(),
        entry_ids(&shuffled).collect::<Vec<_>>()
    );

    harness
        .send(Command::InsertPlaylistFilesAroundCurrent {
            before: Vec::new(),
            after: vec![sibling],
        })
        .unwrap();
    let edited = harness.wait(|state| state.playlist.len() == 4 && !state.playlist_shuffled);
    let prior_ids = entry_ids(&shuffled).collect::<Vec<_>>();
    assert_eq!(
        entry_ids(&edited)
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
#[ignore = "requires provisioned libmpv; undoes shuffles before libmpv reports them"]
fn undoing_a_shuffle_at_once_restores_the_displayed_order() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let paths = [
        "catalog.mkv",
        "moving-square.avi",
        "external-tone.wav",
        "track-languages.mkv",
    ]
    .map(|name| {
        root.join("tests/fixtures")
            .join(name)
            .to_string_lossy()
            .into_owned()
    });
    harness.send(Command::SetPauseWhenOpen(true)).unwrap();
    harness.send(Command::OpenFiles(paths.to_vec())).unwrap();
    let opened =
        harness.wait(|state| state.phase == Phase::Paused && state.playlist.len() == paths.len());
    let original = entry_ids(&opened).collect::<Vec<_>>();
    // Most shuffles change the order, so repeats cover the unreported change.
    for step in 1..=20 {
        let delay = f64::from(step) / 10.0;
        harness.send(Command::TogglePlaylistShuffle).unwrap();
        harness.send(Command::TogglePlaylistShuffle).unwrap();
        harness.send(Command::SubtitleDelay(delay)).unwrap();
        harness.wait(|state| {
            (state.subtitle_delay - delay).abs() < 0.001
                && !state.playlist_shuffled
                && entry_ids(state).eq(original.iter().copied())
        });
    }
}
