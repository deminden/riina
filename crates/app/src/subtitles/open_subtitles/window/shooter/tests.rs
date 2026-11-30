use super::*;
use riina_core::{Command, Phase, Playback};
use std::sync::{Mutex, mpsc::TryRecvError};

#[test]
fn direct_download_attaches_current_matches_once_and_discards_retired_jobs()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let playback = Playback {
        generation: 12,
        phase: Phase::Paused,
        ..Playback::default()
    };
    let media = Media::capture(&app, &playback).unwrap();
    let playback = Arc::new(Mutex::new(Arc::new(playback)));
    let (sender, engine) = CommandSender::recording(4);
    let search = Search::default();
    let paths = vec!["shooter-1.srt".to_owned(), "shooter-3.ass".into()];
    let partial = || {
        Ok(Batch {
            paths: paths.clone(),
            total: 3,
            first_error: Some("A match was unavailable.".into()),
        })
    };

    let job = search.begin(media).unwrap();
    assert!(search.begin(media).is_none());
    job.finish(&app, &playback, &sender, partial());
    assert_eq!(
        engine.commands.try_recv(),
        Ok(Command::AddSubtitlesForMedia {
            generation: 12,
            paths: paths.clone(),
        })
    );
    let status = app.get_status();
    assert!(status.contains("Queued 2 of 3"));

    let retired = search.begin(media).unwrap();
    app.set_media_request_generation(1);
    let replacement = Media::capture(&app, &lock(&playback)).unwrap();
    let current = search.begin(replacement).unwrap();
    retired.finish(&app, &playback, &sender, partial());
    assert!(search.begin(replacement).is_none());
    app.set_media_request_generation(2);
    current.finish(&app, &playback, &sender, partial());
    assert_eq!(engine.commands.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(app.get_status(), status);
    Ok(())
}
