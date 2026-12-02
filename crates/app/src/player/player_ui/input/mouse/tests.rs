use super::*;
use riina_ui::{PlayerLayoutState, PlayerPreferences, PlayerSidebarState};
use slint::{
    LogicalPosition, LogicalSize,
    platform::{PointerEventButton, WindowEvent as PointerEvent},
    winit_030::winit::event::DeviceId,
};
use std::{cell::Cell, sync::Arc};

#[test]
fn video_drag_moves_the_window_once_and_preserves_the_next_click()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    app.set_loaded(true);
    app.window().set_size(LogicalSize::new(900.0, 700.0));
    app.show()?;
    slint::platform::update_timers_and_animations();

    let drags = Rc::new(Cell::new(0));
    let singles = Rc::new(Cell::new(0));
    let doubles = Rc::new(Cell::new(0));
    let actions = app.global::<PlayerControlActions>();
    let drag_count = drags.clone();
    actions.on_drag_player_window(move || drag_count.set(drag_count.get() + 1));
    let single_count = singles.clone();
    actions.on_single_click_action(move |_| single_count.set(single_count.get() + 1));
    let double_count = doubles.clone();
    actions.on_double_click_action(move |_| double_count.set(double_count.get() + 1));

    let position = |x| LogicalPosition::new(x, 145.0);
    let dispatch = |event| app.window().dispatch_event(event);
    let press = |x| {
        dispatch(PointerEvent::PointerPressed {
            position: position(x),
            button: PointerEventButton::Left,
        })
    };
    let release = |x| {
        dispatch(PointerEvent::PointerReleased {
            position: position(x),
            button: PointerEventButton::Left,
        })
    };
    let motion = |x| {
        dispatch(PointerEvent::PointerMoved {
            position: position(x),
        })
    };
    let expire_click = || {
        i_slint_backend_testing::mock_elapsed_time(
            riina_ui::double_click_interval(app.window()) + Duration::from_millis(1),
        );
    };

    press(80.0);
    motion(83.0);
    release(83.0);
    assert_eq!((drags.get(), singles.get(), doubles.get()), (0, 1, 0));
    expire_click();

    press(80.0);
    motion(84.0);
    motion(100.0);
    release(80.0);
    assert_eq!((drags.get(), singles.get(), doubles.get()), (1, 1, 0));
    press(80.0);
    release(80.0);
    assert_eq!((drags.get(), singles.get(), doubles.get()), (1, 2, 0));
    expire_click();

    app.set_fullscreen(true);
    press(80.0);
    motion(100.0);
    release(100.0);
    assert_eq!((drags.get(), singles.get(), doubles.get()), (1, 3, 0));
    app.hide()?;
    Ok(())
}

#[test]
fn video_click_dismisses_only_edge_to_edge_sidebars() -> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    app.set_loaded(true);
    app.window().set_size(LogicalSize::new(900.0, 700.0));
    app.global::<PlayerPreferences>()
        .set_disable_animations(true);
    app.show()?;
    let panels = app.global::<PlayerSidebarState>();
    let layout = app.global::<PlayerLayoutState>();
    let singles = Rc::new(Cell::new(0));
    let single_count = singles.clone();
    app.global::<PlayerControlActions>()
        .on_single_click_action(move |_| single_count.set(single_count.get() + 1));
    let click_between_sidebars = || {
        panels.set_leading_sidebar(4);
        panels.set_sidebar(6);
        slint::platform::update_timers_and_animations();
        let position = LogicalPosition::new(450.0, 145.0);
        let button = PointerEventButton::Left;
        app.window()
            .dispatch_event(PointerEvent::PointerPressed { position, button });
        app.window()
            .dispatch_event(PointerEvent::PointerReleased { position, button });
    };

    click_between_sidebars();
    assert_eq!(
        (
            panels.get_leading_sidebar(),
            panels.get_sidebar(),
            singles.get()
        ),
        (0, 0, 0)
    );

    i_slint_backend_testing::mock_elapsed_time(
        riina_ui::double_click_interval(app.window()) + Duration::from_millis(1),
    );
    layout.set_edge_to_edge_video(false);
    click_between_sidebars();
    assert_eq!(
        (
            panels.get_leading_sidebar(),
            panels.get_sidebar(),
            singles.get()
        ),
        (4, 6, 1)
    );
    app.hide()?;
    Ok(())
}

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
