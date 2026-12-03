use super::Harness;
use crate::CatalogSelection;
use riina_core::{Command, Phase, Playback, TrackKind};
use riina_ui::PlayerMenuActions;
use slint::ComponentHandle;

pub(super) fn exercise_transport_settings(harness: &Harness) {
    let app = &harness.app;
    app.global::<riina_ui::PlayerControlActions>()
        .invoke_set_paused(false);
    harness.expect(Command::SetPaused(false));
    app.global::<PlayerMenuActions>().invoke_frame_step();
    harness.expect(Command::FrameStep);
    app.global::<PlayerMenuActions>().invoke_frame_back_step();
    harness.expect(Command::FrameBackStep);
    app.global::<PlayerMenuActions>().invoke_adjust_chapter(-1);
    harness.expect(Command::AdjustChapter(-1));
    app.global::<riina_ui::PlayerControlActions>()
        .invoke_subtitle_seek(1);
    harness.expect(Command::SubtitleSeek(1));
    app.global::<PlayerMenuActions>().invoke_reset_speed();
    harness.expect(Command::Speed(1.0));
    app.global::<riina_ui::PlayerSidebarActions>()
        .invoke_set_speed_slider(16.0);
    harness.expect(Command::Speed(4.0));
    let actions = app.global::<riina_ui::PlayerSidebarActions>();
    let speed = actions.invoke_set_speed_text("1.2345675".into());
    assert!(speed.accepted);
    assert_eq!(
        speed.display_text.as_str(),
        crate::localized_number::format_up_to_six_decimals(1.234567)
    );
    harness.expect(Command::Speed(1.234567));
    assert!(!actions.invoke_set_speed_text("invalid".into()).accepted);
    assert_eq!(app.get_status(), "Enter a numeric playback speed");
    harness.expect_idle();
    for (lane, command) in [
        (riina_ui::DelayLane::Audio, Command::AudioDelay(1.2345)),
        (
            riina_ui::DelayLane::PrimarySubtitle,
            Command::SubtitleDelay(1.2345),
        ),
        (
            riina_ui::DelayLane::SecondarySubtitle,
            Command::SecondarySubtitleDelay(1.2345),
        ),
    ] {
        let delay = actions.invoke_set_delay_text(lane, "1.2345000".into());
        assert!(delay.accepted);
        assert_eq!(
            delay.display_text.as_str(),
            crate::localized_number::format_delay(1.2345)
        );
        harness.expect(command);
    }
    app.global::<PlayerMenuActions>().invoke_cycle_ab_loop();
    harness.expect(Command::CycleAbLoop);
    app.global::<PlayerMenuActions>().invoke_toggle_file_loop();
    harness.expect(Command::ToggleFileLoop);
    app.global::<PlayerMenuActions>()
        .invoke_toggle_file_repeat();
    harness.expect(Command::ToggleLoopMode(riina_core::LoopMode::File));
    app.global::<PlayerMenuActions>()
        .invoke_toggle_playlist_repeat();
    harness.expect(Command::ToggleLoopMode(riina_core::LoopMode::Playlist));
    app.global::<riina_ui::PlayerControlActions>()
        .invoke_execute_mpv_input_action("cycle pause".into());
    harness.expect(Command::MpvInputAction("cycle pause".into()));
}

pub(super) fn exercise_transport_and_tracks(harness: &Harness) {
    let app = &harness.app;
    app.global::<PlayerMenuActions>().invoke_toggle_pause();
    harness.expect(Command::TogglePause);
    app.global::<PlayerMenuActions>().invoke_stop();
    harness.expect(Command::Stop(Some(
        app.get_media_request_generation().cast_unsigned(),
    )));
    app.global::<PlayerMenuActions>().invoke_seek(17.5);
    harness.expect(Command::Seek {
        seconds: 17.5,
        absolute: true,
    });
    app.global::<PlayerMenuActions>().invoke_seek_relative(-5.0);
    harness.expect(Command::Seek {
        seconds: -5.0,
        absolute: false,
    });
    for (category, kind) in [
        (CatalogSelection::AudioTrack, TrackKind::Audio),
        (CatalogSelection::PrimarySubtitle, TrackKind::Sub),
        (CatalogSelection::VideoTrack, TrackKind::Video),
    ] {
        app.global::<PlayerMenuActions>()
            .invoke_select_item(category, "9007199254740993".into());
        harness.expect(Command::SelectTrack {
            kind,
            id: Some(9007199254740993),
        });
    }
    app.global::<PlayerMenuActions>()
        .invoke_select_item(CatalogSelection::SecondarySubtitle, "no".into());
    harness.expect(Command::SelectSecondarySubtitle(None));
    app.global::<PlayerMenuActions>().invoke_playlist_next();
    harness.expect(Command::PlaylistNext);
    app.global::<riina_ui::PlayerControlActions>()
        .invoke_set_ab_loop_point(0, 1.25);
    harness.expect_idle();
}

fn exercise_jump_time(harness: &Harness) {
    let app = &harness.app;
    let menu = app.global::<PlayerMenuActions>();
    let dialog = app.global::<riina_ui::PlayerDialogState>();
    menu.invoke_open_jump_time_dialog();
    assert!(!dialog.get_jump_time_dialog_visible());

    let mut playback = Playback {
        generation: 1,
        phase: Phase::Paused,
        paused: true,
        position: Some(125.46875),
        duration: Some(126.75),
        ..Playback::default()
    };
    harness.engine.publish(playback.clone());
    app.global::<riina_ui::PlaybackTimelineState>()
        .set_position_label("02:04".into());
    menu.invoke_open_jump_time_dialog();
    assert!(dialog.get_jump_time_dialog_visible());
    assert_eq!(dialog.get_jump_time_draft(), "02:05.469");
    dialog.invoke_jump_to_time("invalid".into());
    assert!(dialog.get_jump_time_dialog_visible());
    assert!(dialog.get_jump_time_invalid());
    harness.expect_idle();
    dialog.invoke_jump_to_time("2:05.500".into());
    harness.expect(Command::Seek {
        seconds: 125.5,
        absolute: true,
    });
    assert!(!dialog.get_jump_time_dialog_visible());
    assert!(!dialog.get_jump_time_invalid());

    playback.phase = Phase::Ended;
    harness.engine.publish(playback.clone());
    menu.invoke_open_jump_time_dialog();
    assert_eq!(dialog.get_jump_time_draft(), "02:06.750");
    playback.generation = 2;
    playback.phase = Phase::Paused;
    playback.position = None;
    harness.engine.publish(playback.clone());
    dialog.invoke_jump_to_time("0.750".into());
    assert!(!dialog.get_jump_time_dialog_visible());
    harness.expect_idle();

    menu.invoke_open_jump_time_dialog();
    assert!(dialog.get_jump_time_dialog_visible());
    assert!(dialog.get_jump_time_draft().is_empty());
    dialog.invoke_close_jump_time();
    harness.engine.publish(Playback::default());
}

pub(super) fn exercise_dialogs_and_relative_controls(harness: &Harness) {
    exercise_jump_time(harness);
    let app = &harness.app;
    let dialog = app.global::<riina_ui::PlayerDialogState>();
    app.global::<PlayerMenuActions>()
        .invoke_open_playlist_url_dialog();
    assert!(dialog.get_url_dialog_visible());
    assert!(!dialog.invoke_append_playlist_url("bad url".into()));
    assert!(!dialog.get_url_dialog_error().is_empty());
    harness.expect_idle();
    assert!(dialog.invoke_append_playlist_url(" https://example.com/video.mp4 ".into()));
    harness.expect(Command::AppendFiles(vec![
        "https://example.com/video.mp4".into(),
    ]));
    app.global::<PlayerMenuActions>()
        .invoke_open_playlist_url_dialog();
    assert!(dialog.get_url_dialog_draft().is_empty());
    assert!(dialog.get_url_dialog_error().is_empty());
    dialog.set_url_dialog_visible(false);
    app.global::<PlayerMenuActions>().invoke_browse_files(-1);
    harness.expect_idle();

    app.global::<PlayerMenuActions>().invoke_speed(1.5);
    harness.expect(Command::MultiplySpeed(1.5));
    let controls = app.global::<riina_ui::PlayerPreferences>();
    controls.set_control_vertical_scroll_index(
        riina_core::control_preferences::ScrollAction::PlaybackSpeed.index(),
    );
    controls.set_control_speed_sensitivity(4);
    for (wheel, change) in [(60.0, 0.02), (-60.0, -0.02), (5.0, 0.05)] {
        assert!(
            app.global::<riina_ui::PlayerControlActions>()
                .invoke_scroll_action_request(0.0, wheel)
        );
        harness.expect(Command::ScrollSpeed(change));
    }
    app.global::<PlayerMenuActions>().invoke_adjust_volume(-3.0);
    harness.expect(Command::AdjustVolume {
        delta: -3.0,
        boost: false,
    });
}

pub(super) fn exercise_observation_and_volume(
    harness: &Harness,
) -> Result<(), Box<dyn std::error::Error>> {
    let app = &harness.app;
    harness.publish(Playback {
        generation: 1,
        phase: Phase::Paused,
        paused: true,
        position: Some(1.25),
        duration: Some(10.0),
        seekable: true,
        volume: 45.0,
        title: "Headless fixture".into(),
        ..Playback::default()
    })?;
    harness.expect(Command::SetHdrEnabledWithIcc {
        enabled: false,
        load_icc_profile: true,
    });
    assert!(app.get_loaded());
    assert!(app.get_paused());
    assert_eq!(
        app.global::<riina_ui::PlaybackTimelineState>()
            .get_position(),
        1.25
    );
    assert_eq!(
        app.global::<riina_ui::PlaybackTimelineState>()
            .get_duration(),
        10.0
    );
    assert_eq!(
        app.global::<riina_ui::PlaybackAudioState>().get_volume(),
        45.0
    );
    assert_eq!(app.get_media_title(), "Headless fixture");

    app.global::<riina_ui::PlayerControlActions>()
        .invoke_seek_timeline(0.25);
    harness.expect(Command::SeekTimeline {
        fraction: 0.25,
        exact: true,
    });

    app.global::<riina_ui::PlayerControlActions>()
        .invoke_set_ab_loop_point(0, 1.25);
    harness.expect(Command::SetAbLoopPoint {
        point: riina_core::AbLoopPoint::A,
        value: Some(1.25),
    });
    app.global::<riina_ui::PlayerControlActions>()
        .invoke_set_volume(140.0);
    harness.expect(Command::Volume(100.0));
    app.global::<riina_ui::PlayerSidebarActions>()
        .invoke_set_volume_boost(true);
    harness.expect(Command::SetVolumeBoost(true));
    app.global::<riina_ui::PlayerControlActions>()
        .invoke_set_volume(140.0);
    harness.expect(Command::Volume(140.0));
    Ok(())
}

pub(super) fn exercise_controller_arrows(harness: &Harness) {
    use riina_core::osc_preferences::ArrowAction;
    use riina_ui::{
        ControllerArrowPhase, PlayerControlActions, PlayerControlsState, PlayerPreferences,
    };

    let preferences = harness.app.global::<PlayerPreferences>();
    let controls = harness.app.global::<PlayerControlsState>();
    let actions = harness.app.global::<PlayerControlActions>();
    assert_eq!(
        preferences.get_control_arrow_action(),
        ArrowAction::Speed.index()
    );
    actions.invoke_controller_arrow(true, ControllerArrowPhase::Pressed);
    harness.expect(Command::ControllerSpeed {
        speed: 0.5,
        resume: true,
    });
    assert!(controls.get_control_bar_interaction_held());
    actions.invoke_controller_arrow(true, ControllerArrowPhase::Released);
    harness.expect_idle();
    assert!(!controls.get_control_bar_interaction_held());

    preferences.set_control_arrow_action(ArrowAction::Seek.index());
    actions.invoke_controller_arrow(true, ControllerArrowPhase::Activated);
    harness.expect(Command::Seek {
        seconds: -10.0,
        absolute: false,
    });
    actions.invoke_controller_arrow(false, ControllerArrowPhase::Activated);
    harness.expect(Command::Seek {
        seconds: 10.0,
        absolute: false,
    });

    preferences.set_control_arrow_action(ArrowAction::Playlist.index());
    actions.invoke_controller_arrow(true, ControllerArrowPhase::Activated);
    harness.expect(Command::PlaylistPrevious);
    actions.invoke_controller_arrow(false, ControllerArrowPhase::Activated);
    harness.expect(Command::PlaylistNext);
}
