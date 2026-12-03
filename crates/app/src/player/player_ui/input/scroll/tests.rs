use super::*;
use riina_core::{Phase, Playback, control_preferences::SeekType};
use riina_mpv::RecordingEngine;
use riina_ui::PlayerPreferences;
use slint::winit_030::winit::{
    dpi::PhysicalPosition,
    event::{DeviceId, MouseScrollDelta},
};
use std::sync::{Arc, Mutex};

struct Player {
    app: PlayerWindow,
    input: Rc<Input>,
    engine: RecordingEngine,
    _monitor: platform::PlayerScrollMonitor,
}

impl Player {
    fn new(phase: Phase) -> Result<Self, slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        crate::control_preferences::install_player(
            &app,
            &riina_core::control_preferences::Settings {
                horizontal_scroll_action: ScrollAction::Seek,
                vertical_scroll_action: ScrollAction::Volume,
                relative_seek_amount: 2,
                seek_type: SeekType::Exact,
                ..Default::default()
            },
        );
        let playback = Arc::new(Mutex::new(Arc::new(Playback {
            generation: 4,
            phase,
            paused: phase == Phase::Paused,
            seekable: true,
            duration: Some(30.0),
            ..Default::default()
        })));
        let (sender, engine) = CommandSender::recording(16);
        let (input, monitor) = install(&app, &sender, playback);
        Ok(Self {
            app,
            input,
            engine,
            _monitor: monitor,
        })
    }

    fn event(&self, phase: TouchPhase, x: f64, y: f64) {
        assert!(!self.wheel(phase, x, y));
    }

    fn wheel(&self, phase: TouchPhase, x: f64, y: f64) -> bool {
        self.input.window_event(
            self.app.window(),
            &WindowEvent::MouseWheel {
                device_id: DeviceId::dummy(),
                delta: MouseScrollDelta::PixelDelta(PhysicalPosition::new(x, y)),
                phase,
            },
        )
    }

    fn video(&self, x: f32, y: f32) {
        self.app
            .global::<PlayerControlActions>()
            .invoke_scroll_action_request(x, y);
    }

    fn timeline(&self, x: f32, y: f32) {
        self.app
            .global::<PlayerControlActions>()
            .invoke_seek_scroll_action_request(x, y);
    }

    fn assert_commands(&self, expected: &[Command]) {
        assert_eq!(
            self.engine.commands.try_iter().collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn zero_start_waits_for_video_axis_and_first_motion_pauses_before_seeking()
-> Result<(), slint::PlatformError> {
    let player = Player::new(Phase::Playing)?;
    player.event(TouchPhase::Started, 0.0, 0.0);
    player.video(0.0, 0.0);
    player.assert_commands(&[]);
    player.event(TouchPhase::Moved, 20.0, 2.0);
    player.video(20.0, 2.0);
    player.event(TouchPhase::Moved, 10.0, 50.0);
    player.video(10.0, 50.0);
    player.event(TouchPhase::Ended, 5.0, 20.0);
    player.video(5.0, 20.0);
    player.assert_commands(&[
        Command::SetPaused(true),
        Command::SeekWithType {
            seconds: 2.0,
            seek_type: SeekType::Exact,
        },
        Command::SeekWithType {
            seconds: 1.0,
            seek_type: SeekType::Exact,
        },
        Command::SetPaused(false),
        Command::SeekWithType {
            seconds: 0.5,
            seek_type: SeekType::Exact,
        },
    ]);
    player.event(TouchPhase::Ended, 0.0, 0.0);
    player.assert_commands(&[]);
    Ok(())
}

#[test]
fn timeline_cancellation_and_pointer_exit_release_the_gestures_pause()
-> Result<(), slint::PlatformError> {
    let player = Player::new(Phase::Playing)?;
    for end in [
        WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta: MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, 0.0)),
            phase: TouchPhase::Cancelled,
        },
        WindowEvent::CursorLeft {
            device_id: DeviceId::dummy(),
        },
    ] {
        player.event(TouchPhase::Started, 0.0, 0.0);
        player.timeline(0.0, 0.0);
        player.assert_commands(&[Command::SetPaused(true)]);
        player.input.window_event(player.app.window(), &end);
        player.assert_commands(&[Command::SetPaused(false)]);
        player.event(TouchPhase::Moved, 12.0, 0.0);
        player.timeline(12.0, 0.0);
        player.assert_commands(&[]);
    }
    Ok(())
}

#[test]
fn gesture_preserves_a_preexisting_pause() -> Result<(), slint::PlatformError> {
    let player = Player::new(Phase::Paused)?;
    player.event(TouchPhase::Started, 0.0, 20.0);
    player.timeline(0.0, 20.0);
    player.event(TouchPhase::Ended, 0.0, 0.0);
    player.assert_commands(&[Command::SeekWithType {
        seconds: 2.0,
        seek_type: SeekType::Exact,
    }]);
    Ok(())
}

#[test]
fn timeline_gestures_preserve_pause_during_seeking_and_buffering()
-> Result<(), slint::PlatformError> {
    let player = Player::new(Phase::Playing)?;
    let input = &player.input;
    let pause_and_resume = [Command::SetPaused(true), Command::SetPaused(false)];
    for phase in [Phase::Seeking, Phase::Buffering] {
        for paused in [false, true] {
            *riina_core::sync::lock(&input.playback) = Arc::new(Playback {
                generation: 4,
                phase,
                paused,
                seekable: true,
                duration: Some(30.0),
                ..Playback::default()
            });
            let expected = if paused { &[][..] } else { &pause_and_resume };
            input
                .seek
                .start_pointer(&player.app, &input.player, &input.playback, true);
            input
                .seek
                .end_pointer(&player.app, &input.player, &input.playback);
            player.assert_commands(expected);

            player.event(TouchPhase::Started, 0.0, 0.0);
            player.timeline(0.0, 0.0);
            player.event(TouchPhase::Ended, 0.0, 0.0);
            player.assert_commands(expected);
        }
    }
    Ok(())
}

#[test]
fn a_music_mode_handoff_ends_a_finger_seek_and_ignores_its_late_wheel_events()
-> Result<(), slint::PlatformError> {
    use crate::player::presentation::set_music_mode;

    let player = Player::new(Phase::Playing)?;
    player.app.set_loaded(true);
    let mode = player.app.global::<PlayerMusicModeState>();
    player.event(TouchPhase::Started, 20.0, 0.0);
    player.video(20.0, 0.0);
    player.assert_commands(&[
        Command::SetPaused(true),
        Command::SeekWithType {
            seconds: 2.0,
            seek_type: SeekType::Exact,
        },
    ]);

    set_music_mode(&player.app, true);
    player.assert_commands(&[Command::SetPaused(false)]);
    for phase in [TouchPhase::Moved, TouchPhase::Ended] {
        assert!(player.wheel(phase, 0.0, 30.0));
        player.video(0.0, 30.0);
        player.timeline(0.0, 30.0);
    }
    player.assert_commands(&[]);
    assert_eq!(
        mode.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Closed
    );

    player.event(TouchPhase::Started, 0.0, 20.0);
    player.video(0.0, 20.0);
    assert!(matches!(
        player.engine.commands.try_recv(),
        Ok(Command::AdjustVolume { .. })
    ));
    assert_eq!(
        mode.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Trackpad
    );
    set_music_mode(&player.app, false);
    assert_eq!(
        mode.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Closed
    );
    assert!(player.wheel(TouchPhase::Moved, 0.0, 10.0));
    player.video(0.0, 10.0);
    player.assert_commands(&[]);
    Ok(())
}

#[test]
fn a_music_mode_handoff_cannot_resume_a_paused_or_replaced_item() -> Result<(), slint::PlatformError>
{
    use crate::player::presentation::set_music_mode;

    let player = Player::new(Phase::Paused)?;
    set_music_mode(&player.app, true);
    player.event(TouchPhase::Moved, 0.0, 20.0);
    player.timeline(0.0, 20.0);
    player.assert_commands(&[Command::SeekWithType {
        seconds: 2.0,
        seek_type: SeekType::Exact,
    }]);
    set_music_mode(&player.app, false);
    player.event(TouchPhase::Started, 0.0, 0.0);
    player.timeline(0.0, 0.0);
    set_music_mode(&player.app, true);
    player.assert_commands(&[]);

    set_music_mode(&player.app, false);
    *riina_core::sync::lock(&player.input.playback) = Arc::new(Playback {
        generation: 4,
        phase: Phase::Playing,
        seekable: true,
        ..Playback::default()
    });
    player.event(TouchPhase::Started, 0.0, 0.0);
    player.timeline(0.0, 0.0);
    player.assert_commands(&[Command::SetPaused(true)]);
    player.app.set_media_request_generation(1);
    set_music_mode(&player.app, true);
    player.assert_commands(&[]);
    Ok(())
}

#[test]
fn crop_takes_over_a_scroll_pause_until_editing_ends() -> Result<(), Box<dyn std::error::Error>> {
    let player = Player::new(Phase::Playing)?;
    player.app.set_native_video(false);
    player
        .app
        .window()
        .set_size(slint::LogicalSize::new(800.0, 450.0));
    let editor = crate::crop_editor::Editor::default();
    editor.install(
        &player.app,
        player.input.player.clone(),
        player.input.seek.clone(),
    );
    player.event(TouchPhase::Started, 0.0, 0.0);
    player.timeline(0.0, 0.0);
    player.assert_commands(&[Command::SetPaused(true)]);

    let state = Playback {
        generation: 4,
        phase: Phase::Paused,
        paused: true,
        seekable: true,
        video: Some(serde_json::from_value(serde_json::json!({
            "w": 320, "h": 180, "dw": 320, "dh": 180, "rotate": 0
        }))?),
        video_filters: Some(vec![]),
        ..Default::default()
    };
    *riina_core::sync::lock(&player.input.playback) = Arc::new(state.clone());
    editor.observe(&player.app, &state);
    let crop = player.app.global::<PlayerCropState>();

    for (begin, restored_pause) in [
        (
            PlayerWindow::invoke_begin_custom_crop as fn(&PlayerWindow),
            "no",
        ),
        (
            PlayerWindow::invoke_begin_delogo as fn(&PlayerWindow),
            "yes",
        ),
    ] {
        begin(&player.app);
        assert!(crop.get_crop_editing());
        assert!(player.wheel(TouchPhase::Ended, 0.0, 15.0));
        player.video(0.0, 15.0);
        player.timeline(0.0, 15.0);
        let Command::EnterCrop(session) = player.engine.commands.try_recv()? else {
            return Err("Expected the editor to enter crop mode".into());
        };
        player.assert_commands(&[]);
        assert_eq!(
            session.exit_commands(&state, None)?,
            [vec!["set", "pause", restored_pause]]
        );
        crop.invoke_finish_custom_crop(false);
        player.assert_commands(&[Command::ExitCrop {
            session,
            rectangle: None,
        }]);
        assert!(!crop.get_crop_editing());
    }
    Ok(())
}

#[test]
fn mouse_scrub_owns_a_scroll_pause_through_focus_loss() -> Result<(), slint::PlatformError> {
    let player = Player::new(Phase::Playing)?;
    player
        .app
        .global::<PlayerPreferences>()
        .set_pause_when_inactive(true);
    player.event(TouchPhase::Started, 0.0, 0.0);
    player.timeline(0.0, 0.0);
    player.assert_commands(&[Command::SetPaused(true)]);

    let input = &player.input;
    input
        .seek
        .start_pointer(&player.app, &input.player, &input.playback, true);
    assert!(player.wheel(TouchPhase::Ended, 0.0, 20.0));
    player.timeline(0.0, 20.0);
    player.assert_commands(&[]);

    input.window_event(player.app.window(), &WindowEvent::Focused(false));
    assert!(!input.seek.pointer_active());
    input
        .seek
        .end_pointer(&player.app, &input.player, &input.playback);
    player.assert_commands(&[]);
    input.window_event(player.app.window(), &WindowEvent::Focused(true));
    player.assert_commands(&[Command::SetPaused(false)]);
    Ok(())
}

#[test]
fn gesture_discards_input_and_momentum_for_replacement() -> Result<(), slint::PlatformError> {
    let player = Player::new(Phase::Playing)?;
    player.event(TouchPhase::Started, 0.0, 0.0);
    player.timeline(0.0, 0.0);
    player.assert_commands(&[Command::SetPaused(true)]);
    player.app.set_media_request_generation(1);
    player.event(TouchPhase::Moved, 0.0, 20.0);
    player.timeline(0.0, 20.0);
    player.event(TouchPhase::Ended, 0.0, 0.0);
    player
        .app
        .global::<PlayerPreferences>()
        .set_control_vertical_scroll_index(ScrollAction::Seek.index());
    player.input.native.set(ScrollInputState {
        momentum: true,
        phase_empty: true,
        native_delta: Some((0.0, 20.0)),
        precise: Some(true),
        ..Default::default()
    });
    player.video(0.0, 20.0);
    player.assert_commands(&[]);
    Ok(())
}

#[test]
fn focus_return_releases_the_gestures_pause_when_inactive_playback_is_disabled()
-> Result<(), slint::PlatformError> {
    let player = Player::new(Phase::Playing)?;
    player
        .app
        .global::<PlayerPreferences>()
        .set_pause_when_inactive(true);
    player.event(TouchPhase::Started, 0.0, 0.0);
    player.timeline(0.0, 0.0);
    player
        .input
        .window_event(player.app.window(), &WindowEvent::Focused(false));
    player.event(TouchPhase::Ended, 0.0, 0.0);
    player.assert_commands(&[Command::SetPaused(true)]);
    player
        .input
        .window_event(player.app.window(), &WindowEvent::Focused(true));
    player.assert_commands(&[Command::SetPaused(false)]);
    Ok(())
}

#[test]
fn appkit_metadata_follows_matching_winit_events_in_order() {
    let event = |delta_x, winit_phase| platform::NativeScrollEvent {
        delta_x,
        delta_y: 0.0,
        precise: true,
        natural_direction: true,
        phase_empty: false,
        phase_began: winit_phase == TouchPhase::Started,
        phase_ended: winit_phase == TouchPhase::Ended,
        phase_cancelled: false,
        momentum_phase_empty: true,
        winit_phase,
    };
    let mut queue = VecDeque::from([
        event(30.0, TouchPhase::Moved), // Consumed by a native child.
        event(0.0, TouchPhase::Started),
        event(6.0, TouchPhase::Moved),
        event(0.0, TouchPhase::Ended),
    ]);
    for (delta_x, phase) in [
        (0.0, TouchPhase::Started),
        (6.0, TouchPhase::Moved),
        (0.0, TouchPhase::Ended),
    ] {
        let result = matching_appkit(
            &mut queue,
            &platform::WinitWheelInput {
                delta_x,
                delta_y: 0.0,
                precise: true,
                phase,
            },
        );
        assert_eq!(result.map(|event| event.winit_phase), Some(phase));
    }
    assert!(queue.is_empty());
}

#[test]
fn compact_volume_uses_the_finger_lifetime_after_a_zero_start() -> Result<(), slint::PlatformError>
{
    let player = Player::new(Phase::Playing)?;
    player.app.set_loaded(true);
    let mode = player.app.global::<PlayerMusicModeState>();
    mode.set_music_mode(true);

    player.event(TouchPhase::Started, 0.0, 0.0);
    player.video(0.0, 0.0);
    assert_eq!(
        mode.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Closed
    );
    player.event(TouchPhase::Moved, 0.0, 20.0);
    player.video(0.0, 20.0);
    assert_eq!(
        mode.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Trackpad
    );
    player.event(TouchPhase::Cancelled, 0.0, 0.0);
    assert_eq!(
        mode.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Closed
    );

    player
        .app
        .global::<PlayerPreferences>()
        .set_control_horizontal_scroll_index(ScrollAction::Volume.index());
    player.event(TouchPhase::Started, 0.0, 0.0);
    player.video(0.0, 0.0);
    assert_eq!(
        mode.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Trackpad
    );
    player.event(TouchPhase::Ended, 0.0, 0.0);
    assert_eq!(
        mode.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Closed
    );
    assert!(matches!(
        player
            .engine
            .commands
            .try_iter()
            .collect::<Vec<_>>()
            .as_slice(),
        [Command::AdjustVolume { .. }]
    ));
    Ok(())
}

#[test]
fn compact_trackpad_feedback_closes_on_end_without_retiring_manual_volume()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    app.set_loaded(true);
    let mode = app.global::<PlayerMusicModeState>();
    mode.set_music_mode(true);

    let mut input = ScrollInputState::default();
    input.record_winit(platform::WinitWheelInput {
        delta_x: 0.0,
        delta_y: 12.0,
        precise: true,
        phase: TouchPhase::Started,
    });
    input.show_music_volume(&app);
    assert_eq!(
        mode.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Trackpad
    );
    finish_music_volume_scroll(&app);
    assert_eq!(
        mode.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Closed
    );

    input.momentum = true;
    input.show_music_volume(&app);
    assert_eq!(
        mode.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Closed
    );
    mode.set_music_mode_volume_panel(MusicModeVolumePanel::Manual);
    finish_music_volume_scroll(&app);
    assert_eq!(
        mode.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Manual
    );
    Ok(())
}
