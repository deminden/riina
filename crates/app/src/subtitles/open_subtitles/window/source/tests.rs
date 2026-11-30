use super::*;
use riina_core::{Phase, PlaylistEntry};

#[test]
fn stream_search_uses_provider_specific_titles_and_keeps_shooter_local()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let reference =
        "https://viewer:secret@media.example/folder/Episode%20One.mkv?policy=a%2Fb#private";
    let mut state = Playback {
        phase: Phase::Paused,
        generation: 9,
        active_playlist_entry: Some(2),
        title: "Observed programme title".into(),
        playlist: vec![
            PlaylistEntry {
                id: 1,
                filename: "other.mkv".into(),
                title: Some("Previous file".into()),
                current: true,
                playing: false,
            },
            PlaylistEntry {
                id: 2,
                filename: reference.into(),
                title: None,
                current: false,
                playing: true,
            },
        ]
        .into(),
        ..Playback::default()
    };
    let query = |state: &Playback, provider| {
        let Source::Choice {
            media, path, query, ..
        } = Source::for_media(&app, state, provider).ok().unwrap()
        else {
            panic!("expected a chooser")
        };
        assert_eq!(media.generation, 9);
        assert!(path.is_none());
        query
    };
    assert_eq!(
        query(&state, Provider::OpenSubtitles),
        "Observed programme title"
    );
    assert_eq!(query(&state, Provider::Assrt), "Episode One");
    for native_fallback in [
        reference,
        "Episode One.mkv?policy=a/b",
        "Episode One.mkv#private",
        "MEDIA.EXAMPLE/folder/Episode One.mkv",
        "https%3A%2F%2Fmedia.example%2Fepisode.mkv",
    ] {
        state.title = native_fallback.into();
        assert_eq!(query(&state, Provider::OpenSubtitles), "Episode One");
    }
    assert!(matches!(
        Source::for_media(&app, &state, Provider::Shooter),
        Err("Shooter.cn requires a local media file.")
    ));

    let mut rows = state.playlist.to_vec();
    rows[1].filename = "https://media.example/?private=1".into();
    state.playlist = rows.into();
    state.title = "media.example/?private=1".into();
    assert_eq!(query(&state, Provider::OpenSubtitles), "");
    assert!(is_stream_title("Who Am I?"));
    assert!(is_stream_title("Spider-Man: No Way Home"));
    assert!(!is_stream_title(reference));
    assert!(!is_stream_title(
        "https:media.example/episode.mkv?policy=a/b"
    ));
    assert!(local_path("-").is_none());
    Ok(())
}
