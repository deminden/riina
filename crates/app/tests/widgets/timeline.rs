use super::*;

#[test]
fn player_and_music_timelines_distinguish_playhead_and_loop_tracking() {
    let app = player(0);
    let timeline = app.global::<PlaybackTimelineState>();
    timeline.set_seekable(true);
    timeline.set_duration(100.0);
    timeline.set_position(20.0);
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

    for compact in [false, true] {
        music.set_music_mode(compact);
        flush();
        gestures.take();
        let slider = field(&app, "Playback position");
        let origin = slider.absolute_position();
        let size = slider.size();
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

        move_to(at(0.3));
        assert!(previews.take().iter().any(|seconds| *seconds > 0.0));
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
