use super::*;

#[test]
fn floating_controller_follows_the_pointer_and_saves_only_a_completed_drag() {
    let app = player(0);
    let controller = ElementHandle::find_by_element_id(&app, "PlayerController::root")
        .next()
        .unwrap();
    let controls = app.global::<PlayerControlsState>();
    let layout = app.global::<PlayerLayoutState>();
    let position = || {
        (
            layout.get_control_bar_position_horizontal(),
            layout.get_control_bar_position_vertical(),
        )
    };
    let initial = position();
    let saved = Rc::new(RefCell::new(Vec::new()));
    let recorded = saved.clone();
    let weak = app.as_weak();
    app.on_layout_settings_changed(move || {
        let app = weak.upgrade().unwrap();
        let layout = app.global::<PlayerLayoutState>();
        recorded.borrow_mut().push((
            layout.get_control_bar_position_horizontal(),
            layout.get_control_bar_position_vertical(),
        ));
    });

    let origin = controller.absolute_position();
    let at = |dx, dy| LogicalPosition::new(origin.x + 32.0 + dx, origin.y + 7.0 + dy);
    let button = PointerEventButton::Left;
    let dispatch = |event| {
        app.window().dispatch_event(event);
        flush();
    };
    let start = || {
        dispatch(WindowEvent::PointerPressed {
            position: at(0.0, 0.0),
            button,
        });
    };
    let drag = |dx, dy| {
        dispatch(WindowEvent::PointerMoved {
            position: at(dx, dy),
        });
        assert!(controls.get_control_bar_interaction_held());
        let current = controller.absolute_position();
        assert!((current.x - origin.x - dx).abs() < 0.1);
        assert!((current.y - origin.y - dy).abs() < 0.1);
        assert_eq!(position(), initial);
        assert!(saved.borrow().is_empty());
    };

    start();
    drag(52.0, -25.0);
    drag(83.0, -51.0);
    dispatch(WindowEvent::PointerExited);
    assert!(!controls.get_control_bar_interaction_held());
    assert_eq!(position(), initial);
    assert_eq!(controller.absolute_position(), origin);
    assert!(saved.borrow().is_empty());

    start();
    drag(52.0, -25.0);
    drag(83.0, -51.0);
    dispatch(WindowEvent::PointerReleased {
        position: at(83.0, -51.0),
        button,
    });
    assert!(!controls.get_control_bar_interaction_held());
    let current = controller.absolute_position();
    assert!((current.x - origin.x - 83.0).abs() < 0.1);
    assert!((current.y - origin.y + 51.0).abs() < 0.1);
    assert_ne!(position(), initial);
    assert_eq!(saved.borrow().as_slice(), [position()]);
}

#[test]
fn floating_controller_saves_right_to_left_placement_from_the_right_edge() {
    let app = player(0);
    let layout = app.global::<PlayerLayoutState>();
    layout.set_right_to_left(true);
    layout.set_control_bar_position_horizontal(0.65);
    flush();
    let controller = ElementHandle::find_by_element_id(&app, "PlayerController::root")
        .next()
        .unwrap();
    let origin = controller.absolute_position();
    let center = origin.x + controller.size().width / 2.0;
    assert!((center - 350.0).abs() < 0.1);

    let start = LogicalPosition::new(origin.x + 32.0, origin.y + 7.0);
    let end = LogicalPosition::new(start.x + 80.0, start.y);
    app.window().dispatch_event(WindowEvent::PointerPressed {
        position: start,
        button: PointerEventButton::Left,
    });
    app.window()
        .dispatch_event(WindowEvent::PointerMoved { position: end });
    flush();
    assert!((controller.absolute_position().x - origin.x - 80.0).abs() < 0.1);
    assert!((layout.get_control_bar_position_horizontal() - 0.65).abs() < 0.001);
    app.window().dispatch_event(WindowEvent::PointerReleased {
        position: end,
        button: PointerEventButton::Left,
    });
    flush();
    assert!((layout.get_control_bar_position_horizontal() - 0.57).abs() < 0.001);
    assert!((controller.absolute_position().x - origin.x - 80.0).abs() < 0.1);
}

#[test]
fn floating_controller_keeps_its_drag_margin_when_center_snapping_is_enabled() {
    let app = player(0);
    app.window().set_size(LogicalSize::new(476.0, 900.0));
    flush();
    let controller = ElementHandle::find_by_element_id(&app, "PlayerController::root")
        .next()
        .unwrap();
    let origin = controller.absolute_position();
    assert!((origin.x - 8.0).abs() < 0.1);

    let start = LogicalPosition::new(origin.x + 32.0, origin.y + 7.0);
    app.window().dispatch_event(WindowEvent::PointerPressed {
        position: start,
        button: PointerEventButton::Left,
    });
    app.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(start.x - 8.0, start.y),
    });
    flush();
    assert!((controller.absolute_position().x - 10.0).abs() < 0.1);
    app.window().dispatch_event(WindowEvent::PointerExited);
    flush();
    assert!((controller.absolute_position().x - origin.x).abs() < 0.1);
}

#[test]
fn wheel_preferences_apply_to_the_sliders_and_leave_the_compact_volume_button_active() {
    let app = player(0);
    app.global::<PlayerControlsState>()
        .set_controls_visible(true);
    app.global::<PlaybackAudioState>()
        .set_has_active_audio_track(true);
    let timeline = app.global::<PlaybackTimelineState>();
    timeline.set_seekable(true);
    timeline.set_duration(100.0);
    let actions = app.global::<PlayerControlActions>();
    let requests = Rc::new(RefCell::new(Vec::new()));
    let recorded = requests.clone();
    actions.on_seek_scroll_action_request(move |_, _| {
        recorded.borrow_mut().push("seek");
        true
    });
    let recorded = requests.clone();
    actions.on_volume_scroll_action_request(move |_, _| {
        recorded.borrow_mut().push("volume");
        true
    });
    let recorded = requests.clone();
    actions.on_scroll_action_request(move |_, _| {
        recorded.borrow_mut().push("window");
        true
    });
    let scroll = |label, role| {
        let control = element_with_role(&app, label, role);
        let origin = control.absolute_position();
        let size = control.size();
        let position =
            LogicalPosition::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0);
        app.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        app.window().dispatch_event(WindowEvent::PointerScrolled {
            position,
            delta_x: 0.0,
            delta_y: 60.0,
        });
        flush();
        requests.take()
    };

    let check_timeline = || {
        let prefs = app.global::<PlayerPreferences>();
        prefs.set_control_disable_play_slider_scrolling(false);
        flush();
        assert_eq!(
            scroll("Playback position", AccessibleRole::Slider),
            ["seek"]
        );
        prefs.set_control_disable_play_slider_scrolling(true);
        flush();
        assert!(scroll("Playback position", AccessibleRole::Slider).is_empty());
    };
    let check_volume_slider = || {
        let prefs = app.global::<PlayerPreferences>();
        prefs.set_control_disable_volume_slider_scrolling(false);
        flush();
        assert_eq!(scroll("Volume", AccessibleRole::Slider), ["volume"]);
        prefs.set_control_disable_volume_slider_scrolling(true);
        flush();
        assert!(scroll("Volume", AccessibleRole::Slider).is_empty());
    };

    check_timeline();
    check_volume_slider();

    let music = app.global::<PlayerMusicModeState>();
    music.set_music_mode(true);
    app.window().set_size(LogicalSize::new(300.0, 259.0));
    flush();
    assert_eq!(scroll("Volume", AccessibleRole::Button), ["volume"]);
    assert_eq!(
        music.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Closed
    );

    music.set_music_mode_volume_panel(MusicModeVolumePanel::Manual);
    flush();
    check_volume_slider();
    assert_eq!(scroll("Mute", AccessibleRole::Button), ["volume"]);
    check_timeline();
}

#[test]
fn music_mode_clocks_keep_equal_space_for_longer_time_labels() {
    let app = player(0);
    app.window().set_size(LogicalSize::new(300.0, 259.0));
    app.global::<PlayerMusicModeState>().set_music_mode(true);
    app.global::<PlayerPreferences>()
        .set_control_show_remaining_time(true);
    let timeline = app.global::<PlaybackTimelineState>();
    timeline.set_seekable(true);
    timeline.set_duration(7_200.0);
    for (elapsed, remaining) in [("00:25.123", "-1:59:34.877"), ("1:55:12.432", "-04:47.568")] {
        timeline.set_position_label(elapsed.into());
        timeline.set_duration_label(remaining.into());
        flush();
        let played = field(&app, &format!("Elapsed time: {elapsed}"));
        let remaining = field(&app, &format!("Remaining time: {remaining}"));
        assert!((played.size().width - remaining.size().width).abs() < 0.1);
        let slider = field(&app, "Playback position");
        let center = slider.absolute_position().x + slider.size().width / 2.0;
        assert!((center - 150.0).abs() < 0.1);
    }
}

#[test]
fn player_and_music_timelines_distinguish_playhead_and_loop_tracking() {
    let app = player(0);
    let timeline = app.global::<PlaybackTimelineState>();
    timeline.set_seekable(true);
    timeline.set_duration(100.0);
    timeline.set_position(20.0);
    timeline.set_position_label("0:20".into());
    timeline.set_ab_loop_a_known(true);
    timeline.set_ab_loop_a(80.0);
    let music = app.global::<PlayerMusicModeState>();
    let controls = app.global::<PlayerControlsState>();
    let actions = app.global::<PlayerControlActions>();

    let gestures = Rc::new(RefCell::new(Vec::new()));
    let recorded = gestures.clone();
    actions.on_timeline_gesture(move |gesture| recorded.borrow_mut().push(gesture));
    let previews = Rc::new(RefCell::new(Vec::new()));
    let recorded = previews.clone();
    actions.on_timeline_hovered(move |seconds| recorded.borrow_mut().push(seconds));
    let seeks = Rc::new(RefCell::new(Vec::new()));
    let recorded = seeks.clone();
    actions.on_seek_timeline(move |fraction| recorded.borrow_mut().push(fraction));
    let markers = Rc::new(RefCell::new(Vec::new()));
    let recorded = markers.clone();
    actions
        .on_set_ab_loop_point(move |point, seconds| recorded.borrow_mut().push((point, seconds)));

    for (music_mode, height) in [(false, 24.0), (true, 20.0)] {
        music.set_music_mode(music_mode);
        flush();
        gestures.take();
        let slider = field(&app, "Playback position");
        let origin = slider.absolute_position();
        let size = slider.size();
        let clock = field(&app, "Elapsed time: 0:20");
        let clock_center = clock.absolute_position().y + clock.size().height / 2.0;
        assert!((size.height - height).abs() < 0.1);
        assert!((origin.y + size.height / 2.0 - clock_center).abs() < 0.1);
        let at = |fraction| {
            LogicalPosition::new(
                origin.x + 1.5 + (size.width - 3.0) * fraction,
                origin.y + size.height / 2.0,
            )
        };
        let dispatch = |event| {
            app.window().dispatch_event(event);
            flush();
        };
        let press = |position| {
            dispatch(WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Left,
            })
        };
        let release = |position| {
            dispatch(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            })
        };
        let move_to = |position| dispatch(WindowEvent::PointerMoved { position });

        move_to(at(0.18));
        assert!(
            previews
                .take()
                .iter()
                .any(|seconds| (*seconds - 18.0).abs() < 0.1)
        );
        move_to(at(0.3));
        assert!(
            previews
                .take()
                .iter()
                .any(|seconds| (*seconds - 30.0).abs() < 0.1)
        );
        press(at(0.3));
        move_to(at(0.55));
        assert!(controls.get_control_bar_dragging());
        assert_eq!(previews.take(), [-1.0]);
        assert!(
            seeks
                .take()
                .iter()
                .any(|fraction| (*fraction - 0.55).abs() < 0.02)
        );
        release(at(0.55));
        assert!(!controls.get_control_bar_dragging());
        assert_eq!(
            gestures.take(),
            [TimelineGesture::Playhead, TimelineGesture::Finished]
        );

        press(at(0.8));
        move_to(at(0.72));
        release(at(0.72));
        assert_eq!(
            gestures.take(),
            [TimelineGesture::LoopPoint, TimelineGesture::Finished]
        );
        assert!(
            markers
                .take()
                .iter()
                .any(|(point, seconds)| *point == 0 && (*seconds - 72.0).abs() < 2.0)
        );
        assert!(seeks.take().is_empty());
    }
}

#[test]
fn loop_knobs_keep_capture_and_apply_priority_at_the_pressed_point() {
    let app = player(0);
    let timeline = app.global::<PlaybackTimelineState>();
    timeline.set_seekable(true);
    timeline.set_duration(100.0);
    timeline.set_position(20.0);
    timeline.set_ab_loop_a_known(true);
    timeline.set_ab_loop_b_known(true);
    timeline.set_ab_loop_a(60.0);
    timeline.set_ab_loop_b(60.0);
    flush();

    let gestures = Rc::new(RefCell::new(Vec::new()));
    let recorded = gestures.clone();
    let actions = app.global::<PlayerControlActions>();
    actions.on_timeline_gesture(move |gesture| recorded.borrow_mut().push(gesture));
    let markers = Rc::new(RefCell::new(Vec::new()));
    let recorded = markers.clone();
    actions
        .on_set_ab_loop_point(move |point, seconds| recorded.borrow_mut().push((point, seconds)));

    let slider = field(&app, "Playback position");
    let origin = slider.absolute_position();
    let size = slider.size();
    let at = |fraction| {
        LogicalPosition::new(
            origin.x + 1.5 + (size.width - 3.0) * fraction,
            origin.y + size.height / 2.0,
        )
    };
    let press = |fraction| {
        app.window().dispatch_event(WindowEvent::PointerPressed {
            position: at(fraction),
            button: PointerEventButton::Left,
        });
        flush();
    };
    let release = |fraction| {
        app.window().dispatch_event(WindowEvent::PointerReleased {
            position: at(fraction),
            button: PointerEventButton::Left,
        });
        flush();
    };
    let move_to = |fraction| {
        app.window().dispatch_event(WindowEvent::PointerMoved {
            position: at(fraction),
        });
        flush();
    };
    let marker_b = field(&app, "A-B loop B");
    assert_eq!(
        marker_b.accessible_role(),
        Some(i_slint_backend_testing::AccessibleRole::Slider)
    );
    marker_b.set_accessible_value("125");
    assert_eq!(markers.take(), [(1, 100.0)]);

    press(0.6);
    assert_eq!(gestures.take(), [TimelineGesture::LoopPoint]);
    assert!(markers.borrow().is_empty());
    move_to(0.2);
    timeline.set_ab_loop_b(20.0);
    flush();
    move_to(0.1);
    let points = markers.take();
    assert_eq!(points.len(), 2);
    assert_eq!(points[0].0, 1);
    assert_eq!(points[1].0, 1);
    assert!((points[1].1 - 10.0).abs() < 0.01);
    timeline.set_ab_loop_b(60.0);
    flush();
    assert!(
        marker_b
            .accessible_value()
            .and_then(|value| value.parse::<f32>().ok())
            .is_some_and(|seconds| (seconds - 10.0).abs() < 0.01)
    );
    release(0.1);
    assert_eq!(gestures.take(), [TimelineGesture::Finished]);

    timeline.set_ab_loop_a(20.0);
    timeline.set_ab_loop_b(20.0);
    flush();
    press(0.2);
    release(0.2);
    assert_eq!(
        gestures.take(),
        [TimelineGesture::Playhead, TimelineGesture::Finished]
    );
    assert!(markers.borrow().is_empty());

    timeline.set_ab_loop_a(60.0);
    timeline.set_ab_loop_b(40.0);
    flush();
    press(0.6);
    move_to(0.4);
    timeline.set_ab_loop_a(40.0);
    flush();
    move_to(0.3);
    let points = markers.take();
    assert_eq!(points.len(), 2);
    assert!(points.iter().all(|(point, _)| *point == 0));
    timeline.set_ab_loop_a_known(false);
    flush();
    move_to(0.1);
    release(0.1);
    assert_eq!(
        gestures.take(),
        [TimelineGesture::LoopPoint, TimelineGesture::Finished]
    );
    assert!(markers.borrow().is_empty());
}
