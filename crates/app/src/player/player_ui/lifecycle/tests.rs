use super::*;
use riina_mpv::RecordingEngine;
use std::{sync::Arc, time::Duration};

fn playing() -> Playback {
    Playback {
        generation: 4,
        phase: Phase::Playing,
        paused: false,
        ..Playback::default()
    }
}

fn playback(state: Playback) -> PlaybackStore {
    Arc::new(std::sync::Mutex::new(Arc::new(state)))
}

fn record(engine: &RecordingEngine) -> Vec<Command> {
    engine.commands.try_iter().collect()
}

#[test]
fn native_owner_minimize_owns_pause_and_rejects_restore_after_a_new_open()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let owner = crate::NativeVideoHost::new()?;
    let (commands, engine) = CommandSender::recording(4);
    install_pause_on_minimize(&app, Some(owner.as_weak()), playback(playing()), commands);
    app.global::<PlayerPreferences>()
        .set_pause_when_minimized(true);
    let flush_changes = || i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);

    app.window().set_minimized(true);
    flush_changes();
    assert!(record(&engine).is_empty());

    owner.window().set_minimized(true);
    flush_changes();
    owner.window().set_minimized(false);
    flush_changes();
    assert_eq!(
        record(&engine),
        [Command::SetPaused(true), Command::SetPaused(false)]
    );

    owner.window().set_minimized(true);
    flush_changes();
    // The UI can request replacement before mpv advances its generation.
    app.set_media_request_generation(1);
    owner.window().set_minimized(false);
    flush_changes();
    assert_eq!(record(&engine), [Command::SetPaused(true)]);
    Ok(())
}

#[test]
fn shared_owner_respects_minimize_preference_changes_and_an_existing_pause()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let state = playback(playing());
    let (commands, engine) = CommandSender::recording(4);
    install_pause_on_minimize(&app, None, state.clone(), commands);
    let prefs = app.global::<PlayerPreferences>();
    let minimize = |minimized| {
        app.window().set_minimized(minimized);
        i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    };

    minimize(true);
    prefs.set_pause_when_minimized(true);
    minimize(false);
    assert!(record(&engine).is_empty());

    *lock(&state) = Arc::new(Playback {
        phase: Phase::Paused,
        paused: true,
        ..playing()
    });
    minimize(true);
    minimize(false);
    assert!(record(&engine).is_empty());

    *lock(&state) = Arc::new(playing());
    minimize(true);
    prefs.set_pause_when_minimized(false);
    minimize(false);
    assert_eq!(record(&engine), [Command::SetPaused(true)]);
    Ok(())
}

#[test]
fn inactive_preference_releases_only_the_current_playing_media() -> Result<(), slint::PlatformError>
{
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let state = playback(playing());
    let (commands, engine) = CommandSender::recording(4);
    let prefs = app.global::<PlayerPreferences>();
    let mut pause = AutomaticPause::new(PauseWhen::Inactive);

    pause.window_changed(&app, &state, &commands, true);
    assert!(record(&engine).is_empty());
    prefs.set_pause_when_inactive(true);
    pause.window_changed(&app, &state, &commands, true);
    pause.window_changed(&app, &state, &commands, true);
    pause.window_changed(&app, &state, &commands, false);
    assert_eq!(
        record(&engine),
        [Command::SetPaused(true), Command::SetPaused(false)]
    );

    pause.window_changed(&app, &state, &commands, true);
    app.set_media_request_generation(1);
    pause.window_changed(&app, &state, &commands, false);
    assert_eq!(record(&engine), [Command::SetPaused(true)]);
    Ok(())
}

#[test]
fn resume_uses_observed_generation_and_active_phase() -> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let playing = playing();
    let current = MediaScope::current(&app, &playing);
    for (generation, phase, resume) in [
        (4, Phase::Playing, true),
        (4, Phase::Paused, true),
        (4, Phase::Buffering, true),
        (4, Phase::Seeking, true),
        (4, Phase::Stopped, false),
        (5, Phase::Paused, false),
    ] {
        let next = Playback {
            generation,
            phase,
            paused: true,
            ..playing.clone()
        };
        let mut pause = AutomaticPause::new(PauseWhen::Minimized);
        assert_eq!(pause.change(current, &playing, true), Some(true));
        assert_eq!(
            pause.change(MediaScope::current(&app, &next), &next, false),
            resume.then_some(false)
        );
        assert_eq!(pause.change(current, &playing, false), None);
    }
    Ok(())
}

#[test]
fn rejected_automatic_pause_cannot_later_resume_the_player() -> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let state = playback(playing());
    let (commands, engine) = CommandSender::recording(1);
    app.global::<PlayerPreferences>()
        .set_pause_when_minimized(true);
    let mut pause = AutomaticPause::new(PauseWhen::Minimized);

    assert!(commands.send(Command::Volume(40.0)).is_ok());
    pause.window_changed(&app, &state, &commands, true);
    assert_eq!(record(&engine), [Command::Volume(40.0)]);
    pause.window_changed(&app, &state, &commands, false);
    assert!(record(&engine).is_empty());
    Ok(())
}
