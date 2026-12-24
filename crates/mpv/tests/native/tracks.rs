use super::*;

#[test]
#[ignore = "requires provisioned libmpv; verifies external attachment replies"]
fn failed_manual_tracks_report_their_kind_without_replacing_media() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let media = root.join("tests/fixtures/moving-square.avi");
    let command = Command::Load(media.to_string_lossy().into_owned());
    harness.send(command.clone()).unwrap();
    harness.wait(|state| state.phase == Phase::Playing);
    harness.send(Command::SetPaused(true)).unwrap();
    let paused = harness.wait(|state| state.phase == Phase::Paused);
    let scratch = riina_test_support::TempDir::new("external-track-failures").unwrap();
    let missing = |name| scratch.path().join(name).to_string_lossy().into_owned();

    let mut sequence = 0;
    for (command, kind) in [
        (Command::AddAudio(missing("audio.wav")), TrackKind::Audio),
        (
            Command::AddSubtitle(missing("captions.srt")),
            TrackKind::Sub,
        ),
        (Command::AddVideo(missing("video.mkv")), TrackKind::Video),
    ] {
        harness.send(command).unwrap();
        let failed = harness.wait(|state| {
            state
                .track_attachment_failure
                .is_some_and(|failure| failure.sequence > sequence && failure.kind == kind)
        });
        sequence = failed.track_attachment_failure.unwrap().sequence;
        assert_eq!(failed.generation, paused.generation);
        assert_eq!(failed.tracks, paused.tracks);
        assert!(failed.paused);
        assert_eq!(failed.error(), paused.error());
    }

    harness.send(command).unwrap();
    let next =
        harness.wait(|state| state.phase.has_loaded_file() && state.generation > paused.generation);
    assert!(next.track_attachment_failure.is_none());
    harness
        .send(Command::AddMatchedSubtitles {
            generation: next.generation,
            paths: vec![missing("automatic.srt")],
            selection: riina_core::subtitle_controls::MatchSelection::Preserve,
        })
        .unwrap();
    harness.send(Command::SubtitleDelay(0.25)).unwrap();
    let failed_match = harness.wait(|state| state.subtitle_delay.to_bits() == 0.25_f64.to_bits());
    assert!(failed_match.track_attachment_failure.is_none());
    assert_eq!(failed_match.error(), next.error());
}

#[test]
#[ignore = "requires provisioned libmpv; verifies discovery priority and explicit subtitle choice"]
fn matched_subtitle_order_preserves_an_explicit_track_selection() {
    let root = fixture_root();
    let scratch = riina_test_support::TempDir::new("subtitle-priority").unwrap();
    let harness = Harness::with_options(&root, vec![("sub-auto".into(), "no".into())]).unwrap();
    let media = root.join("tests/fixtures/moving-square.avi");
    harness
        .send(Command::Load(media.to_string_lossy().into_owned()))
        .unwrap();
    let media = harness.wait(|state| state.phase == Phase::Playing);
    harness.send(Command::SetPaused(true)).unwrap();
    harness.wait(|state| state.phase == Phase::Paused);

    let subtitle = |name| {
        let path = scratch.path().join(name);
        std::fs::write(&path, "1\n00:00:00,000 --> 00:00:04,500\nCaption\n").unwrap();
        path.to_string_lossy().into_owned()
    };
    let preferred = subtitle("Film.priority.srt");
    let other = subtitle("Film.standard.srt");
    let fresh = subtitle("Film.priority.additional.srt");
    let disabled = subtitle("Film.keep-none.srt");
    let after_secondary = subtitle("Film.after-secondary.srt");
    let track_id = |state: &Playback, path: &str| {
        state.tracks.iter().find_map(|track| {
            track
                .external_filename
                .as_deref()
                .filter(|file| riina_core::media_reference::same_native_path(file, path))
                .map(|_| track.id)
        })
    };
    let load = |paths| {
        harness
            .send(Command::AddMatchedSubtitles {
                generation: media.generation,
                paths,
                selection: riina_core::subtitle_controls::MatchSelection::FirstIfUnselected,
            })
            .unwrap();
    };
    load(vec![preferred.clone(), other.clone()]);
    let loaded = harness.wait(|state| {
        track_id(state, &preferred).is_some()
            && track_id(state, &other).is_some()
            && selected_track(state, TrackKind::Sub).is_some()
    });
    let primary = track_id(&loaded, &preferred);
    assert_eq!(selected_track(&loaded, TrackKind::Sub), primary);

    let manual = track_id(&loaded, &other);
    harness
        .send(Command::SelectTrack {
            kind: TrackKind::Sub,
            id: manual,
        })
        .unwrap();
    harness.wait(|state| selected_track(state, TrackKind::Sub) == manual);
    load(vec![fresh.clone()]);
    let loaded = harness.wait(|state| track_id(state, &fresh).is_some());
    assert_eq!(selected_track(&loaded, TrackKind::Sub), manual);
    assert_eq!(loaded.generation, media.generation);
    assert!(loaded.paused);

    harness
        .send(Command::SelectTrack {
            kind: TrackKind::Sub,
            id: None,
        })
        .unwrap();
    // Deliver the next automatic batch without waiting for the native None reply.
    load(vec![disabled.clone()]);
    let loaded = harness.wait(|state| {
        track_id(state, &disabled).is_some() && selected_track(state, TrackKind::Sub).is_none()
    });
    let sender = harness.player.command_sender();
    let deadline = || std::time::Instant::now() + std::time::Duration::from_secs(3);
    let current_mode = || {
        sender
            .read_mpv_property(
                "options/sid",
                riina_mpv::MpvPropertyFormat::Text,
                deadline(),
            )
            .unwrap()
    };
    assert_eq!(current_mode(), "no");

    let secondary = track_id(&loaded, &disabled);
    let secondary_selected = |state: &Playback| {
        state.tracks.iter().any(|track| {
            Some(track.id) == secondary
                && track.kind == TrackKind::Sub
                && track.selected
                && track.main_selection == Some(1)
        })
    };
    harness
        .send(Command::SelectSecondarySubtitle(secondary))
        .unwrap();
    harness.wait(secondary_selected);
    sender
        .write_mpv_property("sid", "auto".into(), deadline())
        .unwrap();
    assert_eq!(current_mode(), "auto");
    load(vec![disabled, after_secondary.clone()]);
    let loaded = harness.wait(|state| {
        track_id(state, &after_secondary)
            .is_some_and(|id| selected_track(state, TrackKind::Sub) == Some(id))
    });
    assert!(secondary_selected(&loaded));
    assert_eq!(loaded.generation, media.generation);
    assert!(loaded.paused);
}

#[test]
#[ignore = "requires provisioned libmpv; verifies real ISO and BCP 47 track metadata"]
fn multilingual_tracks_preserve_language_metadata_across_subtitle_lanes() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    harness
        .send(Command::Load(
            root.join("tests/fixtures/track-languages.mkv")
                .to_string_lossy()
                .into_owned(),
        ))
        .unwrap();
    let loaded = harness.wait(|state| {
        state.phase == Phase::Playing
            && state
                .tracks
                .iter()
                .filter(|t| t.kind == TrackKind::Sub)
                .count()
                == 7
    });
    for (title, language) in [
        ("English captions", Some("eng")),
        ("German captions", Some("ger")),
        ("French captions", Some("fre")),
        ("Traditional Chinese captions", Some("zh-Hant")),
        ("Brazilian Portuguese captions", Some("pt-BR")),
        // mpv omits und instead of supplying an explicit language property.
        ("Unspecified captions", None),
        ("Unknown captions", Some("qzz")),
    ] {
        let track = loaded
            .tracks
            .iter()
            .find(|track| track.title.as_deref() == Some(title))
            .unwrap();
        assert_eq!(track.lang.as_deref(), language, "{title}");
    }
    harness.send(Command::TogglePause).unwrap();
    harness.wait(|state| state.paused);
    let id = |title: &str| {
        loaded
            .tracks
            .iter()
            .find(|track| track.title.as_deref() == Some(title))
            .unwrap()
            .id
    };
    let primary = id("German captions");
    let secondary = id("Traditional Chinese captions");
    harness
        .send(Command::SelectTrack {
            kind: TrackKind::Sub,
            id: Some(primary),
        })
        .unwrap();
    harness.wait(|state| selected_track(state, TrackKind::Sub) == Some(primary));
    harness
        .send(Command::SelectSecondarySubtitle(Some(secondary)))
        .unwrap();
    let both = harness.wait(|state| {
        state
            .tracks
            .iter()
            .any(|track| track.id == secondary && track.selected && track.main_selection == Some(1))
    });
    assert_eq!(selected_track(&both, TrackKind::Sub), Some(primary));
    assert!(both.paused);
    assert_eq!(both.error(), None);
    for track in loaded.tracks.iter() {
        // mpv numbers each track kind independently; ID alone is not identity.
        let observed = both
            .tracks
            .iter()
            .find(|t| t.kind == track.kind && t.id == track.id)
            .unwrap();
        assert_eq!(observed.lang, track.lang);
        assert_eq!(observed.title, track.title);
    }
}

#[test]
#[ignore = "requires provisioned libmpv; verifies native cycling of video audio and external subtitle tracks"]
fn track_cycling_includes_disabled_and_external_tracks() {
    let root = fixture_root();
    let fixture = |name: &str| {
        root.join("tests/fixtures")
            .join(name)
            .to_string_lossy()
            .into_owned()
    };
    let harness = Harness::start(&root).unwrap();
    harness.send(Command::Load(fixture("catalog.mkv"))).unwrap();
    let loaded = harness.wait(|state| {
        state.phase == Phase::Playing
            && state
                .tracks
                .iter()
                .any(|t| t.kind == TrackKind::Audio && t.selected)
    });
    let internal_audio = selected_track(&loaded, TrackKind::Audio).unwrap();
    let video = selected_track(&loaded, TrackKind::Video).unwrap();
    harness.send(Command::TogglePause).unwrap();
    harness.wait(|state| state.paused);
    harness
        .send(Command::AddAudio(fixture("external-tone.wav")))
        .unwrap();
    let external = harness.wait(|state| {
        state
            .tracks
            .iter()
            .any(|t| t.kind == TrackKind::Audio && t.external && t.selected)
    });
    let external_audio = selected_track(&external, TrackKind::Audio).unwrap();
    assert_ne!(internal_audio, external_audio);
    for expected in [None, Some(internal_audio), Some(external_audio)] {
        harness.send(Command::CycleTrack(TrackKind::Audio)).unwrap();
        let cycled = harness.wait(|state| selected_track(state, TrackKind::Audio) == expected);
        assert!(cycled.paused);
        assert_eq!(cycled.error(), None);
        assert_eq!(selected_track(&cycled, TrackKind::Video), Some(video));
    }
    harness
        .send(Command::AddSubtitle(fixture("manual-captions.srt")))
        .unwrap();
    let subtitle = harness.wait(|state| {
        state
            .tracks
            .iter()
            .any(|t| t.kind == TrackKind::Sub && t.external && t.selected)
    });
    let subtitle_id = selected_track(&subtitle, TrackKind::Sub).unwrap();
    for expected in [None, Some(subtitle_id)] {
        harness.send(Command::CycleTrack(TrackKind::Sub)).unwrap();
        let cycled = harness.wait(|state| selected_track(state, TrackKind::Sub) == expected);
        assert!(cycled.paused);
        assert_eq!(cycled.error(), None);
        assert_eq!(
            selected_track(&cycled, TrackKind::Audio),
            Some(external_audio)
        );
    }
    for expected in [None, Some(video)] {
        harness.send(Command::CycleTrack(TrackKind::Video)).unwrap();
        let cycled = harness.wait(|state| selected_track(state, TrackKind::Video) == expected);
        assert!(cycled.paused);
        assert_eq!(cycled.error(), None);
        assert_eq!(
            selected_track(&cycled, TrackKind::Audio),
            Some(external_audio)
        );
        assert_eq!(selected_track(&cycled, TrackKind::Sub), Some(subtitle_id));
    }
}

#[test]
#[ignore = "requires provisioned libmpv; turns off both tracks and opens the next file"]
fn a_file_opens_after_every_track_was_switched_off() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let media = root.join("tests/fixtures/catalog.mkv");
    let open = Command::Load(media.to_string_lossy().into_owned());
    harness.send(open.clone()).unwrap();
    let first = harness.wait(|state| state.phase == Phase::Playing);
    let turn_off = |kind| {
        harness
            .send(Command::SelectTrack { kind, id: None })
            .unwrap()
    };
    turn_off(TrackKind::Video);
    let selected = |state: &Playback, kind| {
        (state.tracks.iter()).any(|track| track.kind == kind && track.selected)
    };
    harness.wait(|state| !selected(state, TrackKind::Video));
    turn_off(TrackKind::Audio);
    harness.wait(|state| state.idle_for_finalization() || state.phase == Phase::Ended);
    harness.send(open).unwrap();
    let next =
        harness.wait(|state| state.phase == Phase::Playing && state.generation > first.generation);
    // The first choice still holds, and only the one that left nothing to play is over.
    assert!(!selected(&next, TrackKind::Video));
    assert!(selected(&next, TrackKind::Audio));
}

#[test]
#[ignore = "requires provisioned libmpv; cycles both tracks off and opens the next file"]
fn a_file_opens_after_cycling_every_track_off() {
    let root = fixture_root();
    let harness = Harness::start(&root).unwrap();
    let media = root.join("tests/fixtures/moving-square.avi");
    let open = Command::Load(media.to_string_lossy().into_owned());
    harness.send(open.clone()).unwrap();
    let first = harness.wait(|state| state.phase == Phase::Playing);
    let selected = |state: &Playback, kind| {
        (state.tracks.iter()).any(|track| track.kind == kind && track.selected)
    };
    harness.wait(|state| selected(state, TrackKind::Audio) && selected(state, TrackKind::Video));
    harness.send(Command::CycleTrack(TrackKind::Video)).unwrap();
    harness.wait(|state| !selected(state, TrackKind::Video));
    harness.send(Command::CycleTrack(TrackKind::Audio)).unwrap();
    harness.wait(|state| state.idle_for_finalization() || state.phase == Phase::Ended);
    harness.send(open).unwrap();
    let next =
        harness.wait(|state| state.phase == Phase::Playing && state.generation > first.generation);
    assert!(selected(&next, TrackKind::Audio));
}
