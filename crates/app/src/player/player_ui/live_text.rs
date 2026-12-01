//! Paused-frame capture and asynchronous recognition are scoped to one frame identity.
use crate::{PlayerWindow, platform::text_recognition};
use riina_core::{Phase, Playback, Preferences, video_controls::Rotation};
use riina_mpv::CommandSender;
use riina_ui::{PlayerMenuActions, PlayerRenderedVideo, VideoPicture};
use slint::ComponentHandle;
use std::{path::Path, rc::Rc};

mod capture;
mod menu;
mod sampling;

pub(super) fn observe(app: &PlayerWindow, previous: Option<&Playback>, state: &Playback) {
    let rendering = app.global::<PlayerRenderedVideo>();
    if previous.is_none_or(|old| old.video_picture != state.video_picture) {
        let picture = state.video_picture.map(|rect| VideoPicture {
            x: rect.x as f32,
            y: rect.y as f32,
            width: rect.width as f32,
            height: rect.height as f32,
        });
        rendering.set_live_text_picture(picture.unwrap_or_default());
    }
    let rotation = picture_rotation(state);
    if previous.is_none_or(|old| picture_rotation(old) != rotation) {
        rendering.set_live_text_rotation(rotation.degrees() as i32);
    }
    let eligible = can_sample(state);
    app.set_live_text_frame_paused(eligible);
    if eligible
        && previous.is_none_or(|old| {
            !can_sample(old)
                || capture::FrameKey::from_playback(old) != capture::FrameKey::from_playback(state)
                || old.finished_frame_capture_requests != state.finished_frame_capture_requests
        })
    {
        app.invoke_live_text_frame_changed();
    }
}

fn picture_rotation(state: &Playback) -> Rotation {
    // Effective output rotation incorporates metadata and the user option.
    let degrees = state
        .display_video_parameters()
        .and_then(|video| video.rotate)
        .or(state.video_rotation)
        .unwrap_or_default();
    Rotation::from_degrees(degrees.rem_euclid(360)).unwrap_or(Rotation::Zero)
}

fn can_sample(state: &Playback) -> bool {
    state.phase == Phase::Paused && !state.seeking && state.display_video_parameters().is_some()
}

pub(super) fn initialize(app: &PlayerWindow, enabled: bool, use_system_services: bool) {
    app.set_live_text_enabled(enabled);
    app.global::<PlayerRenderedVideo>()
        .set_live_text_regions(slint::ModelRc::new(slint::VecModel::from(Vec::new())));
    app.set_live_text_available(false);
    if use_system_services && text_recognition::SUPPORTED {
        let weak = app.as_weak();
        let probe = text_recognition::check_availability(move |available| {
            // The result has no recipient once its window or event loop closes.
            let _ = crate::background::to_ui(weak, move |app| {
                app.set_live_text_available(available);
                if !available {
                    app.set_live_text_enabled(false);
                }
            });
        });
        if let Err(error) = probe {
            crate::diagnostics::warn!("Could not check Live Text availability: {error}");
        }
    }
}

pub(super) fn install_actions(app: &PlayerWindow, prefs_path: &Path) {
    let live_text_parent = app.as_weak();
    let live_text_path = prefs_path.to_owned();
    app.global::<PlayerMenuActions>()
        .on_toggle_live_text(move || {
            let Some(app) = live_text_parent.upgrade() else {
                return;
            };
            if !app.get_live_text_available() {
                app.set_status("Live Text is unavailable on this system".into());
                return;
            }
            let enabled = !app.get_live_text_enabled();
            let result = crate::preference_store::update(
                &live_text_path,
                &Preferences::default(),
                |preferences| {
                    preferences.live_text_enabled = enabled;
                    Ok(())
                },
            );
            match result {
                Ok(()) => app.set_live_text_enabled(enabled),
                Err(error) => crate::diagnostics::report(
                    &app,
                    format!("Could not save Live Text preference: {error}"),
                ),
            }
        });
}

pub(super) fn install(
    app: &PlayerWindow,
    sender: CommandSender,
    latest: crate::PlaybackStore,
) -> Option<Rc<slint::Timer>> {
    text_recognition::SUPPORTED.then(|| {
        menu::install(app, latest.clone());
        sampling::install(app, sender, latest)
    })
}

#[cfg(test)]
mod tests {
    use super::capture::{CaptureAction, CaptureState, FrameKey, RecognitionKey};
    use super::*;
    use riina_core::Command;
    use std::{sync::Arc, time::Duration};

    #[test]
    fn sampling_runs_only_for_an_eligible_paused_frame() -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        let playback = crate::PlaybackStore::default();
        *riina_core::sync::lock(&playback) = Arc::new(paused());
        let (sender, recording) = CommandSender::recording(4);
        let timer = sampling::install(&app, sender, playback);
        assert!(!timer.running());

        app.set_loaded(true);
        app.set_live_text_enabled(true);
        app.set_live_text_available(true);
        app.set_live_text_frame_paused(true);
        i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
        assert!(timer.running());
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(160));
        assert_eq!(recording.commands.try_recv(), Ok(Command::CaptureFrame));
        assert!(!timer.running());

        app.set_picture_in_picture_active(true);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(160));
        assert!(!timer.running());
        assert_eq!(
            recording.commands.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        );
        Ok(())
    }

    #[test]
    fn copying_a_word_and_dismissing_the_selection_restores_player_controls()
    -> Result<(), slint::PlatformError> {
        use i_slint_backend_testing::ElementHandle;
        use slint::{
            LogicalPosition, PhysicalSize, SharedString,
            platform::{Clipboard, Key, PointerEventButton, WindowEvent},
            private_unstable_api::re_exports::WindowInner,
        };
        use std::{cell::Cell, rc::Rc};

        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        let view = app.window();
        view.set_size(PhysicalSize::new(900, 600));
        app.set_loaded(true);
        app.set_paused(true);
        app.set_live_text_enabled(true);
        app.set_live_text_available(true);
        app.set_live_text_frame_paused(true);
        let playback = crate::PlaybackStore::default();
        *riina_core::sync::lock(&playback) = Arc::new(paused());
        menu::install(&app, playback.clone());
        let rendering = app.global::<riina_ui::PlayerRenderedVideo>();
        rendering.set_live_text_regions(slint::ModelRc::new(slint::VecModel::from(vec![
            riina_ui::LiveTextRegion {
                text: "Riina media playback".into(),
                x: 0.2,
                y: 0.3,
                width: 0.6,
                height: 0.08,
            },
        ])));
        app.show()?;
        let update = || i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
        let controller_exists = || {
            ElementHandle::find_by_element_id(&app, "PlayerWindow::osc-bar")
                .next()
                .is_some()
        };
        let press = |text: SharedString| {
            view.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            view.dispatch_event(WindowEvent::KeyReleased { text });
        };
        let hold = |key: Key, action: &dyn Fn()| {
            view.dispatch_event(WindowEvent::KeyPressed { text: key.into() });
            action();
            view.dispatch_event(WindowEvent::KeyReleased { text: key.into() });
            update();
        };
        let recognized_line = || {
            ElementHandle::find_by_accessible_label(&app, "Riina media playback")
                .next()
                .expect("recognized line")
        };
        let copy = || {
            hold(
                if cfg!(target_os = "macos") {
                    Key::Meta
                } else {
                    Key::Control
                },
                &|| press("c".into()),
            );
        };
        let select_word = || {
            recognized_line().mock_single_click(PointerEventButton::Left);
            press(Key::Home.into());
            hold(Key::Shift, &|| {
                for _ in 0..5 {
                    press(Key::RightArrow.into());
                }
            });
            assert!(!controller_exists());
        };
        update();
        let original = recognized_line().absolute_position();
        app.set_video_display_aspect_ratio(4.0);
        update();
        let excluded_bars = app.get_render_height() - app.get_render_width() / 4.0;
        assert!(excluded_bars > 0.0);
        assert!(
            (recognized_line().absolute_position().y - original.y - excluded_bars * 0.2).abs()
                < 1.0
        );
        assert!(controller_exists());
        check_selection_from_menu(&app, &playback, &recognized_line, copy, &press);
        press(Key::Escape.into());
        update();
        assert!(controller_exists());
        select_word();
        copy();

        rendering.set_live_text_picture(VideoPicture {
            x: -0.10,
            y: 0.0,
            width: 1.25,
            height: 1.0,
        });
        update();
        let moved = recognized_line().absolute_position();
        assert!((moved.x - original.x + app.get_render_width() * 0.05).abs() < 1.0);
        assert!((moved.y - original.y).abs() < 1.0);
        assert!(!controller_exists());
        let context = WindowInner::from_pub(view).context();
        assert_eq!(
            context
                .platform()
                .clipboard_text(Clipboard::DefaultClipboard)
                .as_deref(),
            Some("Riina")
        );

        check_rotated_selection(&app, moved, update, &recognized_line, controller_exists);

        let player_actions = app.global::<riina_ui::PlayerControlActions>();
        let playback_key = Rc::new(Cell::new(false));
        let received_key = playback_key.clone();
        player_actions.on_dispatch_key_binding(move |key, _, _, _, _, _| {
            if key.as_str() == SharedString::from(Key::Escape).as_str() {
                received_key.set(true);
            }
            false
        });
        press(Key::Escape.into());
        update();
        assert!(controller_exists());
        assert!(!playback_key.get());

        select_word();
        let playback_click = Rc::new(Cell::new(false));
        let received_click = playback_click.clone();
        player_actions.on_single_click_action(move |_| received_click.set(true));
        let position = LogicalPosition::new(24.0, 160.0);
        view.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        view.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        update();
        assert!(controller_exists());
        assert!(!playback_click.get());

        select_word();
        rendering.set_live_text_regions(slint::ModelRc::default());
        update();
        assert!(controller_exists());
        app.hide()?;
        Ok(())
    }

    fn check_selection_from_menu(
        app: &PlayerWindow,
        playback: &crate::PlaybackStore,
        line: &impl Fn() -> i_slint_backend_testing::ElementHandle,
        copy: impl Fn(),
        press: &impl Fn(slint::SharedString),
    ) {
        use riina_ui::PlaylistPluginPopupState;
        use slint::platform::{Clipboard, Key, PointerEventButton};
        use slint::private_unstable_api::re_exports::WindowInner;

        let popup = app.global::<PlaylistPluginPopupState>();
        let open = || {
            line().mock_single_click(PointerEventButton::Right);
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
            assert!(popup.get_shown());
        };
        open();
        press(Key::DownArrow.into());
        press(Key::Return.into());
        assert!(!popup.get_shown());
        copy();
        assert_eq!(
            WindowInner::from_pub(app.window())
                .context()
                .platform()
                .clipboard_text(Clipboard::DefaultClipboard)
                .as_deref(),
            Some("Riina media playback")
        );

        open();
        let rendering = app.global::<PlayerRenderedVideo>();
        let revision = rendering.get_live_text_menu_command().revision;
        let state = riina_core::sync::lock(playback).clone();
        *riina_core::sync::lock(playback) = Arc::new(Playback {
            seeking: true,
            ..(*state).clone()
        });
        press(Key::DownArrow.into());
        press(Key::Return.into());
        assert!(!popup.get_shown());
        assert_eq!(rendering.get_live_text_menu_command().revision, revision);
        *riina_core::sync::lock(playback) = state;
    }

    fn check_rotated_selection(
        app: &PlayerWindow,
        moved: slint::LogicalPosition,
        update: impl Fn(),
        recognized_line: &impl Fn() -> i_slint_backend_testing::ElementHandle,
        controller_exists: impl Fn() -> bool,
    ) {
        let picture_width = app.get_render_width() * 1.25;
        let picture_height = app.get_render_height();
        let picture_origin = (
            moved.x - 0.2 * picture_width,
            moved.y - 0.3 * picture_height,
        );
        let mut state = Playback {
            video_rotation: Some(0),
            video_output: Some(serde_json::from_str(r#"{"w":900,"h":600,"rotate":0}"#).unwrap()),
            ..paused()
        };
        for (rotation, x, y, width, height) in [
            (90, 0.62, 0.20, 0.08, 0.60),
            (180, 0.20, 0.62, 0.60, 0.08),
            (270, 0.30, 0.20, 0.08, 0.60),
            (0, 0.20, 0.30, 0.60, 0.08),
        ] {
            let previous = state.clone();
            state.video_output.as_mut().unwrap().rotate = Some(rotation);
            observe(app, Some(&previous), &state);
            update();
            let line = recognized_line();
            assert!(
                (line.absolute_position().x - picture_origin.0 - x * picture_width).abs() < 1.0
            );
            assert!(
                (line.absolute_position().y - picture_origin.1 - y * picture_height).abs() < 1.0
            );
            assert!((line.size().width - width * picture_width).abs() < 1.0);
            assert!((line.size().height - height * picture_height).abs() < 1.0);
            assert!(!controller_exists());
        }
    }

    fn paused() -> Playback {
        Playback {
            generation: 3,
            phase: Phase::Paused,
            paused: true,
            position: Some(1.0),
            captured_frame: riina_core::FrameSlot {
                revision: 2,
                ..Default::default()
            },
            finished_frame_capture_requests: 2,
            ..Playback::default()
        }
    }

    #[test]
    fn recognition_waits_for_the_requested_capture_instead_of_reusing_old_pixels() {
        let mut capture = CaptureState::default();
        let mut state = paused();
        assert_eq!(capture.observe(&state), CaptureAction::Capture);
        assert_eq!(capture.observe(&state), CaptureAction::Wait);
        state.captured_frame.revision += 1;
        state.finished_frame_capture_requests += 1;
        let CaptureAction::Recognize(key) = capture.observe(&state) else {
            panic!("Fresh capture not recognized")
        };
        assert!(key.is_current(&state));
        assert_eq!(capture.observe(&state), CaptureAction::Recognize(key));
    }

    #[test]
    fn a_seek_discards_old_recognition_before_another_capture_completes() {
        let state = paused();
        let key = RecognitionKey {
            frame: FrameKey::from_playback(&state),
            capture: state.captured_frame.revision,
        };
        assert!(!key.is_current(&Playback {
            position: Some(2.0),
            ..paused()
        }));
        assert!(!key.is_current(&Playback {
            seeking: true,
            ..paused()
        }));
        assert!(!key.is_current(&Playback {
            completed_seeks: 1,
            ..paused()
        }));
        assert!(!key.is_current(&Playback {
            generation: 4,
            ..paused()
        }));
        assert!(!key.is_current(&Playback {
            phase: Phase::Playing,
            paused: false,
            ..paused()
        }));
    }

    #[test]
    fn a_superseded_capture_finishes_before_requesting_the_new_paused_frame() {
        let mut capture = CaptureState::default();
        assert_eq!(capture.observe(&paused()), CaptureAction::Capture);
        capture.invalidate();
        let mut sought = Playback {
            position: Some(2.0),
            ..paused()
        };
        assert_eq!(capture.observe(&sought), CaptureAction::Wait);
        sought.captured_frame.revision += 1;
        sought.finished_frame_capture_requests += 1;
        assert_eq!(capture.observe(&sought), CaptureAction::Capture);
        assert_eq!(capture.observe(&sought), CaptureAction::Wait);
        sought.captured_frame.revision += 1;
        sought.finished_frame_capture_requests += 1;
        let CaptureAction::Recognize(key) = capture.observe(&sought) else {
            panic!("Replacement capture not recognized")
        };
        assert!(key.is_current(&sought));
    }

    #[test]
    fn failed_admission_and_replaced_media_do_not_block_fresh_capture_requests() {
        let mut capture = CaptureState::default();
        assert_eq!(capture.observe(&paused()), CaptureAction::Capture);
        capture.request_failed();
        assert_eq!(capture.observe(&paused()), CaptureAction::Capture);
        assert_eq!(
            capture.observe(&Playback {
                generation: 4,
                ..paused()
            }),
            CaptureAction::Capture
        );
    }

    #[test]
    fn a_failed_native_capture_retries_without_analyzing_old_pixels() {
        let mut capture = CaptureState::default();
        let mut state = paused();
        assert_eq!(capture.observe(&state), CaptureAction::Capture);
        state.finished_frame_capture_requests += 1;
        assert_eq!(capture.observe(&state), CaptureAction::Capture);
        assert_eq!(capture.observe(&state), CaptureAction::Wait);
    }
}
