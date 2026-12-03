use super::*;
use crate::startup_arguments::Presentation;
use riina_core::Phase;

fn state(app: &crate::PlayerWindow) -> UiObserverState {
    UiObserverState::new(
        VideoOsd::new(false, false, Default::default()),
        Default::default(),
        crate::automatic_music_mode::Controller::install(app, true),
        Rc::default(),
    )
}

#[test]
fn duplicate_lookup_covers_preparation_and_native_loading() {
    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new().unwrap();
    let other = crate::PlayerWindow::new().unwrap();
    app.set_player_manager_ready(true);
    other.set_player_manager_ready(true);
    let observer = ObserverRegistration::new(&app, state(&app));
    let _other = ObserverRegistration::new(&other, state(&other));
    let id = observer.id();
    let path = "https://example.test/clip.avi";
    let duplicate = || {
        crate::media_open::duplicate_player(
            path,
            false,
            [&other, &app]
                .into_iter()
                .map(crate::media_open::current_media),
        )
    };
    id.prepare_open(Some(path));
    assert_eq!(duplicate(), Some(1));

    let (sender, _engine) = riina_mpv::CommandSender::recording(4);
    let mut observed = Playback {
        generation: 4,
        phase: Phase::Playing,
        ..Playback::default()
    };
    let latest = crate::PlaybackStore::default();
    *riina_core::sync::lock(&latest) = Arc::new(observed.clone());
    id.bind_idle_close(&app, latest, sender);
    id.dispatch_open(path, None);
    id.observe_open(&observed);
    assert_eq!(duplicate(), Some(1));
    observed.generation = 5;
    observed.phase = Phase::Loading;
    id.observe_open(&observed);
    assert_eq!(duplicate(), Some(1));

    observed.phase = Phase::Paused;
    observed.playlist = vec![riina_core::PlaylistEntry {
        id: 2,
        filename: path.into(),
        current: true,
        playing: true,
        title: None,
    }]
    .into();
    id.observe_open(&observed);
    assert_eq!(id.opening_reference(), None);
}

#[test]
fn a_replaced_or_cancelled_open_no_longer_claims_the_reference() {
    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new().unwrap();
    let observer = ObserverRegistration::new(&app, state(&app));
    let id = observer.id();
    let first = riina_mpv::StreamAttempt::default();
    id.dispatch_open("https://example.test/previous", Some(first.clone()));
    assert!(id.opening_reference().is_some());
    first.cancel();
    assert_eq!(id.opening_reference(), None);

    id.prepare_open(Some("next.mp4"));
    crate::media_open::invalidate(&app);
    assert_eq!(id.opening_reference(), None);
    id.dispatch_open("last.mp4", None);
    id.observe_open(&Playback {
        generation: 1,
        phase: Phase::Failed,
        ..Playback::default()
    });
    assert_eq!(id.opening_reference(), None);
}

#[test]
fn each_session_owns_its_observations_and_late_delivery_is_ignored() {
    i_slint_backend_testing::init_no_event_loop();
    let first_app = crate::PlayerWindow::new().unwrap();
    let second_app = crate::PlayerWindow::new().unwrap();
    let first = ObserverRegistration::new(&first_app, state(&first_app));
    let second = ObserverRegistration::new(&second_app, state(&second_app));
    let first_id = ObserverId::for_window(&first_app).unwrap();
    let second_id = ObserverId::for_window(&second_app).unwrap();
    let first_scan = first_id.begin_discovery();
    let second_scan = second_id.begin_discovery();
    let first_separate = first_id.begin_separate_preparation();
    let second_separate = second_id.begin_separate_preparation();
    let before_drop = first_id.begin_drop_preparation();
    let latest_drop = first_id.begin_drop_preparation();
    assert!(before_drop.load(Ordering::Relaxed));
    assert!(!first_scan.load(Ordering::Relaxed));
    assert_eq!(crate::media_open::invalidate(&first_app), 1);
    assert!(latest_drop.load(Ordering::Relaxed));
    assert!(first_scan.load(Ordering::Relaxed));
    assert!(!second_scan.load(Ordering::Relaxed));
    assert!(!first_separate.load(Ordering::Relaxed));
    assert!(Arc::ptr_eq(
        &first_separate,
        &first_id.begin_separate_preparation()
    ));
    first.retire_media_preparation();
    assert!(first_separate.load(Ordering::Relaxed));
    assert!(!second_separate.load(Ordering::Relaxed));
    let reopened_separate = first_id.begin_separate_preparation();
    assert!(!reopened_separate.load(Ordering::Relaxed));
    let replacement_scan = first_id.begin_discovery();
    let last_drop = first_id.begin_drop_preparation();
    first_id.lookup().unwrap().borrow_mut().displayed = Some(Arc::default());
    assert!(second.id().lookup().unwrap().borrow().displayed.is_none());
    drop(first);
    assert!(last_drop.load(Ordering::Relaxed));
    assert!(replacement_scan.load(Ordering::Relaxed));
    assert!(reopened_separate.load(Ordering::Relaxed));
    assert!(!second_separate.load(Ordering::Relaxed));
    assert!(!second_scan.load(Ordering::Relaxed));
    assert!(ObserverId::for_window(&first_app).is_none());
    assert!(first_id.lookup().is_none());
    assert!(second.id().lookup().is_some());
}

#[test]
fn idle_eof_is_finalized_once_and_cannot_retire_a_new_media_request() {
    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new().unwrap();
    app.set_player_manager_ready(true);
    let observer = ObserverRegistration::new(&app, state(&app));
    let id = observer.id();
    let mut ended = Playback {
        generation: 1,
        phase: Phase::Ended,
        ..Playback::default()
    };
    let latest = crate::PlaybackStore::default();
    let (commands, engine) = riina_mpv::CommandSender::recording(4);
    id.bind_idle_close(&app, latest.clone(), commands);
    id.finalize_idle_media(&app, &ended);
    assert!(engine.commands.try_recv().is_err());

    ended.idle_active = true;
    *riina_core::sync::lock(&latest) = Arc::new(ended.clone());
    assert_eq!(crate::media_open::invalidate(&app), 1);
    id.finalize_idle_media(&app, &ended);
    assert!(engine.commands.try_recv().is_err());

    ended.generation = 2;
    *riina_core::sync::lock(&latest) = Arc::new(ended.clone());
    let dialog = app.global::<riina_ui::PlayerDialogState>();
    dialog.set_dialog_open(true);
    id.finalize_idle_media(&app, &ended);
    assert!(engine.commands.try_recv().is_err());

    dialog.set_dialog_open(false);
    dialog.invoke_dialog_closed();
    assert_eq!(
        engine.commands.try_recv(),
        Ok(riina_core::Command::Stop(Some(1)))
    );
    id.finalize_idle_media(&app, &ended);
    assert!(engine.commands.try_recv().is_err());

    let stopped = Rc::new(Cell::new(None));
    let observed = stopped.clone();
    observer.bind_stop(move |request| observed.set(Some(request)));
    ended.phase = Phase::Stopped;
    ended.stopped_by = Some(1);
    *riina_core::sync::lock(&latest) = Arc::new(ended.clone());
    dialog.set_dialog_open(true);
    id.notify_stopped(&app, &ended);
    assert_eq!(stopped.get(), None);
    dialog.set_dialog_open(false);
    dialog.invoke_dialog_closed();
    assert_eq!(stopped.get(), Some(1));

    id.supersede_media();
    assert!(id.stop_disposition(&ended, 1).is_none());
    assert!(matches!(
        id.stop_disposition(&ended, 2),
        Some(StopDisposition::Finished)
    ));
    stopped.set(None);
    ended.generation += 1;
    id.notify_stopped(&app, &ended);
    assert_eq!(stopped.get(), Some(1));
}

#[test]
fn only_the_current_stream_attempt_can_retire_an_empty_player() {
    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new().unwrap();
    app.set_player_manager_ready(true);
    let observer = ObserverRegistration::new(&app, state(&app));
    let id = observer.id();
    let latest = crate::PlaybackStore::default();
    let (commands, engine) = riina_mpv::CommandSender::recording(4);
    id.bind_idle_close(&app, latest.clone(), commands);
    assert_eq!(crate::media_open::invalidate(&app), 1);
    id.track_stream_attempt(7);
    let mut cancelled = Playback {
        phase: Phase::Stopped,
        idle_active: true,
        file_feedback: FileFeedback::OpenCancelled { stream_attempt: 6 },
        ..Playback::default()
    };
    *riina_core::sync::lock(&latest) = Arc::new(cancelled.clone());
    id.finalize_idle_media(&app, &cancelled);
    assert!(engine.commands.try_recv().is_err());

    cancelled.file_feedback = FileFeedback::OpenCancelled { stream_attempt: 7 };
    *riina_core::sync::lock(&latest) = Arc::new(cancelled.clone());
    id.finalize_idle_media(&app, &cancelled);
    assert_eq!(
        engine.commands.try_recv(),
        Ok(riina_core::Command::Stop(Some(1)))
    );
    cancelled.stopped_by = Some(1);
    assert!(matches!(
        id.stop_disposition(&cancelled, 1),
        Some(StopDisposition::OpenCancelled { stream_attempt: 7 })
    ));
    id.supersede_media();
    id.track_stream_attempt(8);
    assert!(id.stop_disposition(&cancelled, 1).is_none());
}

#[test]
fn startup_presentation_waits_for_playback_and_is_retired_by_a_new_request() {
    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new().unwrap();
    let mut observer = state(&app);
    let mut playback = Playback::default();
    app.set_media_request_generation(1);
    observer.queue_startup_presentation(1, Presentation::Music);
    playback.begin_load();
    assert_eq!(
        observer.startup_presentation(&app, &playback),
        StartupPresentation::Pending
    );
    playback.phase = Phase::Paused;
    assert_eq!(
        observer.startup_presentation(&app, &playback),
        StartupPresentation::Ready(Presentation::Music)
    );
    assert_eq!(
        observer.startup_presentation(&app, &playback),
        StartupPresentation::None
    );
    observer.queue_startup_presentation(1, Presentation::PictureInPicture);
    app.set_media_request_generation(2);
    assert_eq!(
        observer.startup_presentation(&app, &playback),
        StartupPresentation::None
    );
    assert_eq!(observer.startup_presentation, None);
}

#[test]
fn startup_picture_in_picture_waits_for_video_and_handles_audio_only() {
    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new().unwrap();
    let mut observer = state(&app);
    let mut playback = Playback::default();
    playback.begin_load();
    playback.phase = Phase::Paused;
    app.set_media_request_generation(1);
    observer.queue_startup_presentation(1, Presentation::PictureInPicture);
    assert_eq!(
        observer.startup_presentation(&app, &playback),
        StartupPresentation::Pending
    );

    playback.video = Some(serde_json::from_value(serde_json::json!({"w": 320, "h": 180})).unwrap());
    assert_eq!(
        observer.startup_presentation(&app, &playback),
        StartupPresentation::Ready(Presentation::PictureInPicture)
    );
    assert!(observer.startup_presentation.is_none());

    app.set_media_request_generation(2);
    observer.media_geometry.observe(playback.generation);
    observer.queue_startup_presentation(2, Presentation::PictureInPicture);
    assert_eq!(
        observer.startup_presentation(&app, &playback),
        StartupPresentation::Pending
    );
    playback.begin_load();
    playback.phase = Phase::Paused;
    playback.track_list_observed = true;
    playback.tracks =
        vec![serde_json::from_value(serde_json::json!({"id": 1, "type": "audio"})).unwrap()].into();
    assert_eq!(
        observer.startup_presentation(&app, &playback),
        StartupPresentation::MissingVideo
    );
    assert!(observer.startup_presentation.is_none());
}
