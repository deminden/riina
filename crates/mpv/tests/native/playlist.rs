use super::*;

mod catalog;
mod navigation;
mod queue;
mod shuffle;

fn entry_ids(state: &Playback) -> impl DoubleEndedIterator<Item = i64> + '_ {
    state.playlist.iter().map(|entry| entry.id)
}

#[test]
#[ignore = "requires provisioned libmpv; exercises real catalog workflows"]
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
    external_subtitles_reload_from_disk(&harness, &fixture).unwrap();
    harness
        .send(Command::AddAudio(fixture("external-tone.wav")))
        .unwrap();
    harness.wait(|state| {
        state
            .tracks
            .iter()
            .any(|track| track.kind == TrackKind::Audio && track.external && track.selected)
    });
    audio_delay_steps_keep_the_clock_paused(&harness).unwrap();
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
    let avi_id = append_move_and_remove_entries(&harness, &fixture, &loaded).unwrap();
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

/// Absolute and relative audio delay changes accumulate while playback stays paused.
fn audio_delay_steps_keep_the_clock_paused(harness: &Harness) -> TestResult {
    harness.send(Command::AudioDelay(-0.2))?;
    harness.wait(|state| (state.audio_delay + 0.2).abs() < 0.001);
    // Native relative changes must accumulate even when no UI snapshots are
    // consumed between commands, and must leave the playback clock paused.
    for _ in 0..12 {
        harness.send(Command::AdjustAudioDelay(0.1))?;
    }
    let delayed = harness.wait(|state| (state.audio_delay - 1.0).abs() < 0.001);
    assert!(delayed.paused);
    assert_eq!(delayed.error(), None);
    for _ in 0..2 {
        harness.send(Command::AdjustAudioDelay(-0.5))?;
    }
    let restored = harness.wait(|state| state.audio_delay.abs() < 0.001);
    assert!(restored.paused);
    harness.send(Command::AdjustAudioDelay(-0.1))?;
    harness.wait(|state| (state.audio_delay + 0.1).abs() < 0.001);
    harness.send(Command::AudioDelay(0.0))?;
    let reset = harness.wait(|state| state.audio_delay.abs() < 0.001);
    assert!(reset.paused);
    assert_eq!(reset.error(), None);
    Ok(())
}

/// Append, reorder and remove entries without replacing playback; returns the AVI entry.
fn append_move_and_remove_entries(
    harness: &Harness,
    fixture: &impl Fn(&str) -> String,
    loaded: &riina_core::Playback,
) -> Result<i64, Box<dyn std::error::Error>> {
    harness.send(Command::AppendFiles(vec![
        fixture("moving-square.avi"),
        fixture("external-tone.wav"),
    ]))?;
    let appended = harness.wait(|state| state.playlist.len() == 3);
    assert_eq!(
        appended.generation, loaded.generation,
        "Appending must not replace playback"
    );
    let avi_id = appended.playlist[1].id;
    let wav_id = appended.playlist[2].id;
    harness.send(Command::AppendFiles(vec![fixture("external-tone.wav")]))?;
    let expanded = harness.wait(|state| state.playlist.len() == 4);
    let trailing_wav_id = expanded.playlist[3].id;
    harness.send(Command::MovePlaylistId {
        id: wav_id,
        direction: -1,
    })?;
    harness.wait(|state| state.playlist.len() == 4 && state.playlist[2].id == avi_id);
    harness.send(Command::MovePlaylistId {
        id: wav_id,
        direction: 1,
    })?;
    harness.wait(|state| state.playlist.len() == 4 && state.playlist[1].id == avi_id);
    harness.send(Command::MovePlaylistId {
        id: wav_id,
        direction: -1,
    })?;
    harness.wait(|state| state.playlist.len() == 4 && state.playlist[2].id == avi_id);
    harness.send(Command::RemovePlaylistIds(vec![trailing_wav_id, wav_id]))?;
    harness.wait(|state| state.playlist.len() == 2 && state.playlist[1].id == avi_id);
    Ok(avi_id)
}

/// An external subtitle added again reloads its changed file without a second track.
fn external_subtitles_reload_from_disk(
    harness: &Harness,
    fixture: &impl Fn(&str) -> String,
) -> TestResult {
    let temp = riina_test_support::TempDir::new("native-subtitle-reload")?;
    let subtitle = temp.path().join("updated captions.srt");
    let original = std::fs::read_to_string(fixture("manual-captions.srt"))?;
    std::fs::write(&subtitle, &original)?;
    let subtitle_path = subtitle.to_str().ok_or("The subtitle path is not UTF-8")?;
    harness.send(Command::AddSubtitle(subtitle_path.into()))?;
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
    harness.send(Command::Seek {
        seconds: 0.5,
        absolute: true,
    })?;
    harness.wait(|state| {
        state
            .subtitle_text
            .as_deref()
            .is_some_and(|text| text.contains("café") && text.contains("Привет"))
    });
    let replacement = "Reloaded from disk — café";
    let changed = original.replace("wiina subtitle: café — Привет", replacement);
    assert_ne!(original, changed);
    std::fs::write(&subtitle, changed)?;
    harness.send(Command::AddSubtitle(subtitle_path.into()))?;
    // Re-enter the cue to distinguish a reload from the old displayed text.
    harness.send(Command::SubtitleDelay(0.25))?;
    harness.send(Command::Seek {
        seconds: 0.65,
        absolute: true,
    })?;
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
    harness.send(Command::ToggleSubtitleVisibility)?;
    harness.wait(|state| !state.subtitle_visible);
    harness.send(Command::ToggleSubtitleVisibility)?;
    harness.wait(|state| state.subtitle_visible);
    Ok(())
}
