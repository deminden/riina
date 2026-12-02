use super::*;
use slint::winit_030::winit::event::DeviceId;
use std::{cell::Cell, sync::Arc};

#[test]
fn unrelated_single_clicks_keep_their_own_deadlines() -> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    app.set_loaded(true);
    app.set_paused(true);
    let (sender, received) = CommandSender::recording(4);
    install(&app, &sender, PlaybackStore::default());
    app.global::<PlayerPreferences>()
        .set_control_double_click_index(MouseAction::Fullscreen.index());
    let clicks = app.global::<PlayerControlActions>();
    let delay = riina_ui::double_click_interval(app.window());
    let advance = |duration| {
        i_slint_backend_testing::mock_elapsed_time(duration);
        slint::platform::update_timers_and_animations();
    };

    clicks.invoke_single_click_action(MouseAction::Pause.index());
    advance(delay / 2);
    clicks.invoke_single_click_action(MouseAction::ResetSpeed.index());
    advance(delay / 2 + Duration::from_millis(1));
    assert_eq!(received.commands.try_recv(), Ok(Command::SetPaused(false)));
    assert_eq!(
        received.commands.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    );
    advance(delay / 2);
    assert_eq!(received.commands.try_recv(), Ok(Command::Speed(1.0)));

    clicks.invoke_single_click_action(MouseAction::Pause.index());
    advance(delay / 2);
    clicks.invoke_single_click_action(MouseAction::ResetSpeed.index());
    clicks.invoke_double_click_action(MouseAction::None.index());
    advance(delay);
    assert_eq!(received.commands.try_recv(), Ok(Command::SetPaused(false)));
    assert_eq!(
        received.commands.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    );
    Ok(())
}

#[test]
fn reentering_the_player_cancels_only_a_pending_hide() {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new().unwrap();
    app.set_loaded(true);
    app.set_paused(true);
    let (sender, received) = CommandSender::recording(4);
    let state = install(&app, &sender, PlaybackStore::default());
    app.global::<PlayerPreferences>()
        .set_control_double_click_index(MouseAction::Fullscreen.index());
    let controls = app.global::<PlayerControlsState>();
    let clicks = app.global::<PlayerControlActions>();
    let left = WindowEvent::CursorLeft {
        device_id: DeviceId::dummy(),
    };
    let entered = WindowEvent::CursorEntered {
        device_id: DeviceId::dummy(),
    };
    let advance = || {
        i_slint_backend_testing::mock_elapsed_time(
            riina_ui::double_click_interval(app.window()) + Duration::from_millis(1),
        );
        slint::platform::update_timers_and_animations();
    };

    controls.set_controls_visible(true);
    clicks.invoke_single_click_action(MouseAction::HideOsc.index());
    state.observe(&left);
    state.observe(&entered);
    advance();
    assert!(controls.get_controls_visible());

    clicks.invoke_single_click_action(MouseAction::HideOsc.index());
    state.observe(&left);
    advance();
    assert!(!controls.get_controls_visible());

    clicks.invoke_single_click_action(MouseAction::Pause.index());
    state.observe(&left);
    state.observe(&entered);
    advance();
    assert_eq!(
        received.commands.try_recv(),
        Ok(Command::SetPaused(false)),
        "re-entry should preserve a deferred playback action"
    );

    let fullscreen = Rc::new(Cell::new(0));
    let entered_fullscreen = fullscreen.clone();
    app.global::<PlayerMenuActions>()
        .on_toggle_fullscreen(move || entered_fullscreen.set(entered_fullscreen.get() + 1));
    controls.set_controls_visible(true);
    clicks.invoke_single_click_action(MouseAction::HideOsc.index());
    clicks.invoke_double_click_action(MouseAction::Fullscreen.index());
    advance();
    assert_eq!(fullscreen.get(), 1);
    assert!(controls.get_controls_visible());
}

#[test]
fn replacing_media_discards_the_old_deferred_action() -> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    app.set_loaded(true);
    app.set_paused(true);
    let playback = PlaybackStore::default();
    let (sender, received) = CommandSender::recording(4);
    install(&app, &sender, playback.clone());
    app.global::<PlayerPreferences>()
        .set_control_double_click_index(MouseAction::Fullscreen.index());
    let clicks = app.global::<PlayerControlActions>();
    let advance = || {
        i_slint_backend_testing::mock_elapsed_time(
            riina_ui::double_click_interval(app.window()) + Duration::from_millis(1),
        );
        slint::platform::update_timers_and_animations();
    };

    clicks.invoke_single_click_action(MouseAction::Pause.index());
    app.set_media_request_generation(1);
    advance();
    assert_eq!(
        received.commands.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    );

    clicks.invoke_single_click_action(MouseAction::Pause.index());
    Arc::make_mut(&mut lock(&playback)).generation += 1;
    advance();
    assert_eq!(
        received.commands.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    );

    clicks.invoke_single_click_action(MouseAction::Pause.index());
    advance();
    assert_eq!(received.commands.try_recv(), Ok(Command::SetPaused(false)));
    Ok(())
}
