use super::Harness;
use i_slint_backend_testing::ElementHandle;
use riina_core::{Command, Phase, Playback};
use riina_test_support::TempDir;
use riina_ui::{PlaybackTimelineState, PlayerControlActions, PlayerControlsState, TimelineGesture};
use slint::ComponentHandle;

#[test]
fn live_timeline_preserves_elapsed_and_projects_only_observed_ranges()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_integration_test_with_mock_time();
    let temp = TempDir::new("live-timeline")?;
    let harness = Harness::start(temp.path().join("preferences.json"), false)?;
    let app = &harness.app;
    app.show()?;
    let controls = app.global::<PlayerControlsState>();
    controls.set_controls_visible(true);
    controls.set_controls_rendered(true);
    let state = Playback {
        generation: 1,
        phase: Phase::Playing,
        position: Some(2.0),
        duration: None,
        seekable: false,
        ab_loop_a: Some(0.25),
        ..Playback::default()
    };
    harness.publish(state.clone())?;
    harness.expect(Command::SetHdrEnabledWithIcc {
        enabled: false,
        load_icc_profile: true,
    });
    slint::platform::update_timers_and_animations();
    let slider = || {
        ElementHandle::find_by_accessible_label(app, "Playback position")
            .next()
            .unwrap()
    };
    let timeline = app.global::<PlaybackTimelineState>();
    assert_eq!(timeline.get_position_label(), "00:02");
    assert_eq!(timeline.get_duration_label(), "--:--");
    assert_eq!(slider().accessible_enabled(), Some(false));
    assert_eq!(slider().accessible_value().as_deref(), Some("0"));
    assert!(
        ElementHandle::find_by_accessible_label(app, "A-B loop A")
            .next()
            .is_none()
    );
    slider().invoke_accessible_increment_action();
    let actions = app.global::<PlayerControlActions>();
    actions.invoke_timeline_gesture(TimelineGesture::Playhead);
    actions.invoke_seek_timeline(0.75);
    actions.invoke_set_ab_loop_point(0, 0.75);
    actions.invoke_timeline_gesture(TimelineGesture::Finished);
    harness.expect_idle();

    harness.publish(Playback {
        duration: Some(8.0),
        ..state.clone()
    })?;
    assert_eq!(slider().accessible_enabled(), Some(false));
    assert_eq!(slider().accessible_value_maximum(), Some(8.0));
    assert_eq!(slider().accessible_value().as_deref(), Some("2"));
    actions.invoke_seek_timeline(0.75);
    harness.expect_idle();

    harness.publish(Playback {
        duration: Some(8.0),
        seekable: true,
        ..state.clone()
    })?;
    assert_eq!(slider().accessible_enabled(), Some(true));
    slider().invoke_accessible_increment_action();
    harness.expect(Command::SeekTimeline {
        fraction: 0.375,
        exact: true,
    });

    actions.invoke_timeline_gesture(TimelineGesture::Playhead);
    harness.expect(Command::SetPaused(true));
    harness.publish(Playback {
        phase: Phase::Paused,
        paused: true,
        seekable: true,
        ..state
    })?;
    actions.invoke_seek_timeline(0.75);
    actions.invoke_set_ab_loop_point(0, 0.75);
    harness.expect_idle();
    actions.invoke_timeline_gesture(TimelineGesture::Finished);
    harness.expect(Command::SetPaused(false));
    app.hide()?;
    Ok(())
}
