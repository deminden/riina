use super::*;
use crate::localized_number::format_up_to_six_decimals;
use slint::ComponentHandle;

thread_local! {
    static ENGLISH_FEEDBACK: crate::PlayerWindow = english_feedback_window();
}

fn english_feedback_window() -> crate::PlayerWindow {
    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    app
}

impl Message {
    fn english_caption(&self) -> String {
        ENGLISH_FEEDBACK.with(|app| self.caption(app).to_string())
    }
}

#[test]
fn pending_feedback_uses_the_receiving_windows_language() -> Result<(), Box<dyn std::error::Error>>
{
    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new()?;
    app.set_loaded(true);
    let chapter = action_message(ActionFeedback::Chapter("Opening {1}".into(), 0));
    let previous = loaded();
    let mut state = previous.clone();
    state.subtitle_delay = -1.25;
    let delay = changed(Some(&previous), &state).ok_or("Missing subtitle delay feedback")?;

    let amount = format_up_to_six_decimals(1.25);
    slint::select_bundled_translation("ru")?;
    assert_eq!(
        delay.caption(&app),
        format!("Задержка субтитров: {amount} с раньше")
    );
    assert_eq!(chapter.caption(&app), "Глава: Opening {1}");

    slint::select_bundled_translation("ar")?;
    assert_eq!(
        delay.caption(&app),
        format!("تأخير الترجمة: {amount} ث مبكرًا")
    );
    chapter.present(&app);
    assert_eq!(app.osd_state().get_video_osd_text(), "الفصل: Opening {1}");
    slint::select_bundled_translation("en")?;
    Ok(())
}

#[test]
fn narrow_playback_feedback_keeps_the_delay_value_above_the_progress_bar()
-> Result<(), Box<dyn std::error::Error>> {
    use i_slint_backend_testing::ElementHandle;
    use slint::LogicalSize;

    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new()?;
    riina_ui::bind_caption_text(&app);
    slint::select_bundled_translation("ru")?;
    app.set_loaded(true);
    app.set_show_player_title_row(false);
    app.player_preferences().set_osd_text_size(30.0);
    app.window().set_size(LogicalSize::new(285.0, 240.0));
    app.show()?;

    let previous = loaded();
    let mut state = previous.clone();
    state.audio_delay = -1.25;
    changed(Some(&previous), &state)
        .ok_or("Missing audio delay feedback")?
        .present(&app);
    let osd = app.osd_state();
    assert!(osd.get_video_osd_wrap_text());
    osd.set_video_osd_visible(true);

    let caption = ElementHandle::find_by_element_id(&app, "PlaybackOsd::video-message")
        .next()
        .ok_or("Missing feedback caption")?;
    let progress = ElementHandle::find_by_element_id(&app, "PlaybackOsd::progress-track")
        .next()
        .ok_or("Missing feedback progress")?;
    let controller = ElementHandle::find_by_element_id(&app, "PlayerWindow::osc-bar")
        .next()
        .ok_or("Missing playback controller")?;
    let narrow_height = caption.size().height;
    assert!(caption.absolute_position().y + narrow_height <= progress.absolute_position().y);
    app.window().set_size(LogicalSize::new(800.0, 360.0));
    assert!(narrow_height > caption.size().height);

    let layout = app.layout_state();
    for (position, height) in [(0, 180.0), (1, 220.0), (2, 180.0)] {
        app.window().set_size(LogicalSize::new(285.0, height));
        layout.set_osc_position(position);
        let transport_top = controller.absolute_position().y;
        let transport_bottom = transport_top + controller.size().height;
        if position == 1 {
            assert!(
                caption.absolute_position().y >= transport_bottom,
                "top-docked feedback begins at {} above controller bottom {transport_bottom}",
                caption.absolute_position().y
            );
        } else {
            let caption_top = caption.absolute_position().y;
            let caption_height = caption.size().height;
            let progress_bottom = progress.absolute_position().y + progress.size().height;
            assert!(
                progress_bottom <= transport_top,
                "controller position {position} begins at {transport_top}, +                 feedback ends at {progress_bottom}, caption y={caption_top} height={caption_height}"
            );
        }
    }

    action_message(ActionFeedback::Chapter("Camera notes".into(), 0)).present(&app);
    assert!(!osd.get_video_osd_wrap_text());
    slint::select_bundled_translation("en")?;
    app.hide()?;
    Ok(())
}

fn loaded() -> Playback {
    Playback {
        generation: 1,
        phase: Phase::Paused,
        speed: 1.0,
        video_equalizer: [Some(0); 5],
        hardware_decoding: Some("auto".into()),
        ..Default::default()
    }
}

#[test]
fn explicit_progress_feedback_uses_precise_clock_and_bounded_progress() {
    let message = progress_message(Some(3661.2345), Some(3662.0)).unwrap();
    assert_eq!(message.kind, Kind::Progress);
    assert_eq!(message.english_caption(), "1:01:01.235 / 1:01:02.000");
    assert_eq!(message.progress, Some((3661.2345_f64 / 3662.0) as f32));

    let beyond_end = progress_message(Some(20.0), Some(10.0)).unwrap();
    assert_eq!(beyond_end.progress, Some(1.0));
    assert_eq!(progress_message(Some(1.0), None), None);
    assert_eq!(progress_message(Some(f64::NAN), Some(2.0)), None);
    assert_eq!(progress_message(Some(0.0), Some(0.0)), None);
}

#[test]
fn accepted_action_feedback_uses_reference_stop_chapter_and_playlist_messages() {
    for (action, kind, text) in [
        (ActionFeedback::Stop, Kind::Stop, "Stop".to_owned()),
        (
            ActionFeedback::Chapter("Opening".into(), 0),
            Kind::Chapter,
            "Chapter: Opening".to_owned(),
        ),
        (
            ActionFeedback::PlaylistAdded(3),
            Kind::PlaylistAdd,
            "Added 3 Files to Playlist".to_owned(),
        ),
        (
            ActionFeedback::PlaylistCleared,
            Kind::PlaylistClear,
            "Cleared Playlist".to_owned(),
        ),
    ] {
        let message = action_message(action);
        assert_eq!(message.kind, kind);
        assert_eq!(message.english_caption(), text);
        assert_eq!(message.progress, None);
    }
}

#[test]
fn chapter_feedback_is_consumed_once_and_scoped_to_active_media() {
    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    assert_eq!(feedback.observe(&state), None);
    state.chapter_feedback = Some(riina_core::ChapterFeedback {
        sequence: 1,
        index: 0,
        title: "Opening".into(),
    });
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        "Chapter: Opening"
    );
    assert_eq!(feedback.observe(&state), None);

    state.generation += 1;
    state.chapter_feedback.as_mut().unwrap().sequence += 1;
    assert_eq!(feedback.observe(&state), None);
    assert_eq!(feedback.observe(&state), None);
}

#[test]
fn pause_and_resume_keep_the_clock_values_at_the_confirmed_transition() {
    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    feedback.observe(&state);
    state.paused = true;
    state.position = Some(71.1);
    state.duration = Some(3603.9);
    let paused = feedback.observe(&state).unwrap();
    assert_eq!(paused.english_caption(), "Pause");
    assert_eq!(paused.detail, "01:11 / 1:00:03");
    state.paused = false;
    state.position = Some(72.1);
    state.duration = None;
    let resumed = feedback.observe(&state).unwrap();
    assert_eq!(resumed.english_caption(), "Resume");
    assert_eq!(resumed.detail, "01:12 / --:--");
}

#[test]
fn accepted_filter_feedback_is_consumed_once_and_keeps_its_display_name() {
    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    feedback.observe(&state);
    state.filter_feedback = Some(riina_core::FilterFeedback {
        sequence: 1,
        change: FilterChange::Added("Named preset".into()),
    });
    let added = feedback.observe(&state).unwrap();
    assert_eq!(added.kind, Kind::FilterEdit);
    assert_eq!(added.english_caption(), "Added Filter: Named preset");
    assert_eq!(feedback.observe(&state), None);
    state.filter_feedback = Some(riina_core::FilterFeedback {
        sequence: 2,
        change: FilterChange::Removed,
    });
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        "Removed Filter"
    );
    state.generation += 1;
    assert_eq!(feedback.observe(&state), None);
}

#[test]
fn disabling_speed_feedback_removes_only_queued_speed_messages() {
    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    feedback.observe(&state);
    state.volume += 5.0;
    state.speed = 1.5;
    state.hardware_decoding = Some("no".into());
    assert_eq!(feedback.observe(&state).unwrap().kind, Kind::Volume);
    feedback.set_disable_speed(true);
    assert_eq!(
        feedback.take_pending().unwrap().kind,
        Kind::HardwareDecoding
    );
    feedback.set_disable_speed(false);
    assert_eq!(feedback.take_pending(), None);
}

#[test]
fn disabling_pause_feedback_removes_queued_pause_messages() {
    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    feedback.observe(&state);
    state.aspect_requests += 1;
    state.paused = !state.paused;
    state.volume += 5.0;
    assert_eq!(feedback.observe(&state).unwrap().kind, Kind::Aspect);
    feedback.set_disable_pause_resume(true);
    assert_eq!(feedback.take_pending().unwrap().kind, Kind::Volume);
    feedback.set_disable_pause_resume(false);
    assert_eq!(feedback.take_pending(), None);
}

#[test]
fn coalesced_ab_loop_endpoints_each_receive_feedback() {
    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    assert_eq!(feedback.observe(&state), None);

    state.ab_loop_a = Some(3.0);
    state.ab_loop_b = Some(9.0);
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        "AB-Loop: A 0:03"
    );
    assert_eq!(
        feedback.take_pending().unwrap().english_caption(),
        "AB-Loop: B 0:09"
    );
    assert_eq!(feedback.take_pending(), None);
}

#[test]
fn volume_feedback_progress_tracks_the_default_and_boost_caps() {
    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    state.volume = 40.0;
    assert_eq!(feedback.observe(&state), None);

    state.volume = 100.0;
    let default_cap = feedback.observe(&state).unwrap();
    assert_eq!(default_cap.kind, Kind::Volume);
    assert_eq!(default_cap.english_caption(), "Volume: 100");
    assert_eq!(default_cap.progress, Some(1.0));

    feedback.set_volume_limit(200.0);
    for (volume, progress) in [(125.0, 0.625), (200.0, 1.0), (240.0, 1.0)] {
        state.volume = volume;
        let message = feedback.observe(&state).unwrap();
        assert_eq!(message.kind, Kind::Volume);
        assert_eq!(message.english_caption(), format!("Volume: {volume:.0}"));
        assert_eq!(message.progress, Some(progress));
    }
}

#[test]
fn simultaneous_ab_loop_clear_is_reported_once() {
    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    state.ab_loop_a = Some(3.0);
    state.ab_loop_b = Some(9.0);
    assert_eq!(feedback.observe(&state), None);

    state.ab_loop_a = None;
    state.ab_loop_b = None;
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        "AB-Loop: Cleared"
    );
    assert_eq!(feedback.take_pending(), None);
}

#[test]
fn feedback_requires_confirmed_changes_in_the_same_media_generation() {
    let old = loaded();
    let mut state = old.clone();
    assert_eq!(changed(None, &state), None);
    assert_eq!(changed(Some(&old), &state), None);
    state.speed = 1.234567;
    assert_eq!(
        changed(Some(&old), &state),
        Some(Message {
            kind: Kind::Speed,
            caption: Caption::Speed(1.234567),
            detail: String::new(),
            progress: None
        })
    );
    state.generation += 1;
    assert_eq!(changed(Some(&old), &state), None);
    state.generation = old.generation;
    state
        .notices
        .push(riina_core::NoticeSeverity::Error, "Rejected command".into());
    assert_eq!(state.new_error(Some(&old)), Some("Rejected command"));
    assert_eq!(changed(Some(&old), &state), None);

    // The failure stays current until another file opens. It must not mute later changes.
    let failed = state.clone();
    state.speed = 2.0;
    assert_eq!(state.new_error(Some(&failed)), None);
    assert_eq!(
        changed(Some(&failed), &state).map(|message| message.caption),
        Some(Caption::Speed(2.0))
    );
}

#[test]
fn crop_feedback_reports_confirmed_presets_and_custom_rectangle_changes() {
    use riina_core::crop::{FILTER_LABEL, VideoFilter};

    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    state.video = Some(serde_json::from_value(serde_json::json!({"w": 320, "h": 180})).unwrap());
    state.video_filters = Some(vec![]);
    assert_eq!(feedback.observe(&state), None);

    state.video_filters = Some(vec![VideoFilter {
        name: "crop".into(),
        label: Some(FILTER_LABEL.into()),
        enabled: Some(true),
        params: [("w".into(), "240".into()), ("h".into(), "180".into())].into(),
    }]);
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        "Crop: 4:3"
    );

    state.video_filters = Some(vec![VideoFilter {
        name: "crop".into(),
        label: Some(FILTER_LABEL.into()),
        enabled: Some(true),
        params: [
            ("w".into(), "300".into()),
            ("h".into(), "170".into()),
            ("x".into(), "20".into()),
            ("y".into(), "10".into()),
        ]
        .into(),
    }]);
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        "Crop: (20, 10) (300×170)"
    );

    state.video_filters.as_mut().unwrap()[0]
        .params
        .insert("x".into(), "21".into());
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        "Crop: (21, 10) (300×170)"
    );

    state.video_filters = Some(vec![]);
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        "Crop: None"
    );
    assert_eq!(feedback.observe(&state), None);
}

#[test]
fn crop_feedback_does_not_treat_unknown_filter_state_as_no_crop() {
    use riina_core::crop::{FILTER_LABEL, VideoFilter};

    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    state.video = Some(serde_json::from_value(serde_json::json!({"w": 320, "h": 180})).unwrap());
    assert_eq!(feedback.observe(&state), None);

    state.video_filters = Some(vec![VideoFilter {
        name: "crop".into(),
        label: Some(FILTER_LABEL.into()),
        enabled: Some(true),
        params: [
            ("w".into(), "240".into()),
            ("h".into(), "180".into()),
            ("x".into(), "0".into()),
            ("y".into(), "0".into()),
        ]
        .into(),
    }]);
    assert_eq!(feedback.observe(&state), None);
}

#[test]
fn feedback_consumes_each_observation_independently_of_catalog_updates() {
    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    assert_eq!(feedback.observe(&state), None);
    state.video_equalizer[0] = Some(-27);
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        "Brightness: -27"
    );
    assert_eq!(feedback.observe(&state), None);
    state.speed = 2.0;
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        format!("Speed: {}x", format_up_to_six_decimals(2.0))
    );
    state.position = Some(4.0);
    assert_eq!(feedback.observe(&state), None);
}

#[test]
fn pause_resume_messages_follow_confirmed_playback_state_and_can_be_suppressed() {
    let mut feedback = VideoOsd::new(Default::default(), Default::default());
    let mut state = loaded();
    assert_eq!(feedback.observe(&state), None);
    state.paused = true;
    assert_eq!(feedback.observe(&state).unwrap().english_caption(), "Pause");
    state.paused = false;
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        "Resume"
    );

    feedback.set_disable_pause_resume(true);
    state.paused = true;
    assert_eq!(feedback.observe(&state), None);
    state.video_equalizer[0] = Some(-27);
    assert_eq!(feedback.observe(&state).unwrap().kind, Kind::Equalizer);
    feedback.set_disable_pause_resume(false);
    assert_eq!(feedback.observe(&state), None);
}

#[test]
fn file_start_feedback_obeys_global_and_category_suppression() {
    assert!(file_start_message("clip.mkv", true, OsdSuppression::default()).is_some());
    assert!(file_start_message("clip.mkv", false, OsdSuppression::default()).is_none());
    assert!(
        file_start_message(
            "clip.mkv",
            true,
            OsdSuppression {
                file_start: true,
                ..Default::default()
            }
        )
        .is_none()
    );
    assert!(file_start_message("", true, OsdSuppression::default()).is_none());
}

#[test]
fn speed_suppression_consumes_speed_but_keeps_other_feedback() {
    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    assert_eq!(feedback.observe(&state), None);
    feedback.set_disable_speed(true);
    state.speed = 2.0;
    assert_eq!(feedback.observe(&state), None);
    state.video_equalizer[0] = Some(-27);
    assert_eq!(feedback.observe(&state).unwrap().kind, Kind::Equalizer);
    state.hardware_decoding = Some("no".into());
    state.speed = 3.0;
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        "Hardware Decoding: Off"
    );
    feedback.set_disable_speed(false);
    assert_eq!(feedback.observe(&state), None);
    state.speed = 1.0;
    assert_eq!(feedback.observe(&state).unwrap().kind, Kind::Speed);
}
#[test]
fn equalizer_progress_and_hardware_policy_keep_distinct_semantics() {
    let old = loaded();
    let mut state = old.clone();
    for (value, progress) in [(-100, 0.0), (0, 0.5), (100, 1.0)] {
        let mut previous = old.clone();
        previous.video_equalizer[0] = Some(1);
        state.video_equalizer[0] = Some(value);
        assert_eq!(
            changed(Some(&previous), &state),
            Some(Message {
                kind: Kind::Equalizer,
                caption: Caption::Equalizer(
                    riina_core::video_controls::Equalizer::Brightness,
                    value
                ),
                detail: String::new(),
                progress: Some(progress)
            })
        );
    }
    state = old.clone();
    state.hardware_decoder = Some("no".into());
    assert_eq!(changed(Some(&old), &state), None);
    state.hardware_decoding = Some("no".into());
    assert_eq!(
        changed(Some(&old), &state).unwrap().english_caption(),
        "Hardware Decoding: Off"
    );
    state.hardware_decoding = Some("auto-copy".into());
    assert_eq!(
        changed(Some(&old), &state).unwrap().english_caption(),
        "Hardware Decoding: On"
    );
}
#[test]
fn aspect_feedback_retains_raw_text_repeats_and_native_failures() {
    use riina_core::video_controls::AspectRatio;
    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    assert_eq!(feedback.observe(&state), None);
    for text in ["8:6", "8:6", "Default", "invalid", "١٦:٩"] {
        state.video_aspect = AspectRatio::from_text(text);
        state.aspect_requests += 1;
        state.notices.push(
            riina_core::NoticeSeverity::Error,
            "Native parse failure".into(),
        );
        assert_eq!(
            feedback.observe(&state),
            Some(Message {
                kind: Kind::Aspect,
                caption: Caption::Aspect(text.into()),
                detail: String::new(),
                progress: None,
            })
        );
        assert_eq!(feedback.observe(&state), None);
    }
    state.generation += 1;
    state.aspect_requests += 1;
    assert_eq!(feedback.observe(&state), None);
    assert_eq!(feedback.observe(&state), None);
}

#[test]
fn deinterlace_feedback_uses_confirmed_changes_not_filter_activity() {
    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    state.deinterlace = Some(false);
    assert_eq!(feedback.observe(&state), None);
    for enabled in [true, false] {
        state.deinterlace = Some(enabled);
        assert_eq!(
            feedback.observe(&state),
            Some(Message {
                kind: Kind::Deinterlace,
                caption: Caption::Deinterlace(enabled),
                detail: String::new(),
                progress: None,
            })
        );
        assert_eq!(feedback.observe(&state), None);
        state.deinterlace_active = Some(!enabled);
        assert_eq!(feedback.observe(&state), None);
    }
    state.deinterlace = None;
    assert_eq!(feedback.observe(&state), None);
    state.deinterlace = Some(true);
    state.notices.push(
        riina_core::NoticeSeverity::Error,
        "Native command failure".into(),
    );
    assert_eq!(feedback.observe(&state), None);
    state.notices.clear_current();
    assert_eq!(feedback.observe(&state), None);
    state.generation += 1;
    state.deinterlace = Some(false);
    assert_eq!(feedback.observe(&state), None);
}

#[test]
fn delay_feedback_preserves_lane_direction_and_progress() {
    let old = loaded();
    let mut state = old.clone();
    state.audio_delay = -0.5;
    let audio = changed(Some(&old), &state).unwrap();
    assert_eq!(audio.kind, Kind::AudioDelay);
    assert_eq!(
        audio.english_caption(),
        format!("Audio Delay: {}s Earlier", format_up_to_six_decimals(0.5))
    );
    assert_eq!(audio.progress, Some(0.475));

    let mut old = loaded();
    old.subtitle_delay = 0.0;
    let mut state = old.clone();
    state.subtitle_delay = 1.25;
    let primary = changed(Some(&old), &state).unwrap();
    assert_eq!(primary.kind, Kind::SubtitleDelay);
    assert_eq!(
        primary.english_caption(),
        format!("Subtitle Delay: {}s Later", format_up_to_six_decimals(1.25))
    );
    assert_eq!(primary.progress, Some(0.5625));

    old.secondary_subtitle_delay = Some(0.0);
    state = old.clone();
    state.secondary_subtitle_delay = Some(-2.0);
    let secondary = changed(Some(&old), &state).unwrap();
    assert_eq!(secondary.kind, Kind::SecondarySubtitleDelay);
    assert_eq!(
        secondary.english_caption(),
        format!(
            "Secondary Subtitle Delay: {}s Earlier",
            format_up_to_six_decimals(2.0)
        )
    );
    assert_eq!(secondary.progress, Some(0.4));
}

#[test]
fn subtitle_position_feedback_keeps_primary_and_secondary_lanes_distinct() {
    let mut old = loaded();
    old.subtitle_position = Some(50.0);
    let mut state = old.clone();
    state.subtitle_position = Some(75.0);
    let primary = changed(Some(&old), &state).unwrap();
    assert_eq!(primary.kind, Kind::SubtitlePosition);
    assert_eq!(
        primary.english_caption(),
        format!("Subtitle Position: {}", format_up_to_six_decimals(75.0))
    );
    assert_eq!(primary.progress, Some(0.75));

    old.secondary_subtitle_position = Some(30.0);
    state = old.clone();
    state.secondary_subtitle_position = Some(65.0);
    let secondary = changed(Some(&old), &state).unwrap();
    assert_eq!(secondary.kind, Kind::SecondarySubtitlePosition);
    assert_eq!(
        secondary.english_caption(),
        format!(
            "Secondary Subtitle Position: {}",
            format_up_to_six_decimals(65.0)
        )
    );
    assert_eq!(secondary.progress, Some(0.65));
}

#[test]
fn subtitle_visibility_feedback_identifies_the_changed_lane() {
    let old = loaded();
    let mut state = old.clone();
    state.subtitle_visible = true;
    let primary = changed(Some(&old), &state).unwrap();
    assert_eq!(primary.kind, Kind::SubtitleVisibility);
    assert_eq!(primary.english_caption(), "Subtitles Visible");

    let mut old = loaded();
    old.secondary_subtitle_visible = Some(false);
    let mut state = old.clone();
    state.secondary_subtitle_visible = Some(true);
    let secondary = changed(Some(&old), &state).unwrap();
    assert_eq!(secondary.kind, Kind::SecondarySubtitleVisibility);
    assert_eq!(secondary.english_caption(), "Second Subtitles Visible");
}

#[test]
fn startup_observations_set_the_feedback_baseline_during_the_quiet_period() {
    use riina_core::FileFeedback;
    use std::time::{Duration, Instant};

    let mut feedback = VideoOsd::default();
    let mut state = loaded();
    state.file_feedback = FileFeedback::Loading;
    feedback.observe(&state);
    state.volume = 27.0;
    assert!(feedback.observe(&state).is_none());

    state.file_feedback = FileFeedback::Restarted(Instant::now());
    state.volume = 42.0;
    assert!(feedback.observe(&state).is_none());

    state.file_feedback = FileFeedback::Restarted(Instant::now() - Duration::from_millis(500));
    assert!(feedback.observe(&state).is_none());
    state.volume = 46.0;
    assert_eq!(
        feedback.observe(&state).unwrap().english_caption(),
        "Volume: 46"
    );
}

#[test]
fn track_feedback_uses_selected_track_identity_and_empty_choice() {
    fn audio_track(id: i64, title: &str) -> riina_core::Track {
        riina_core::Track {
            id,
            kind: riina_core::TrackKind::Audio,
            title: Some(title.into()),
            lang: None,
            codec: None,
            selected: true,
            main_selection: None,
            external: false,
            albumart: false,
            external_filename: None,
            is_default: false,
            forced: false,
            channels: None,
            channel_layout: None,
            sample_rate: None,
            width: None,
            height: None,
            frame_rate: None,
        }
    }

    let mut old = loaded();
    old.tracks = vec![audio_track(1, "Main")].into();
    let mut state = old.clone();
    state.tracks = vec![audio_track(2, "Director Commentary")].into();
    let selected = changed(Some(&old), &state).unwrap();
    assert_eq!(selected.kind, Kind::Track);
    assert_eq!(selected.english_caption(), "Audio: #2 Director Commentary");

    state.tracks = Default::default();
    let disabled = changed(Some(&old), &state).unwrap();
    assert_eq!(disabled.kind, Kind::Track);
    assert_eq!(disabled.english_caption(), "Audio: #0 <None>");
}

#[test]
fn rotation_subtitle_scale_and_loop_feedback_use_observed_values() {
    let mut old = loaded();
    old.video_rotation = Some(0);
    let mut state = old.clone();
    state.video_rotation = Some(90);
    let rotation = changed(Some(&old), &state).unwrap();
    assert_eq!(rotation.kind, Kind::Rotation);
    assert_eq!(rotation.english_caption(), "Rotate: 90°");

    old.video_rotation = state.video_rotation;
    old.subtitle_scale = Some(1.0);
    state = old.clone();
    state.subtitle_scale = Some(0.5);
    let scale = changed(Some(&old), &state).unwrap();
    assert_eq!(scale.kind, Kind::SubtitleScale);
    assert_eq!(
        scale.english_caption(),
        format!("Subtitle Scale: {}x", format_up_to_six_decimals(-2.0))
    );

    old.subtitle_scale = state.subtitle_scale;
    old.loop_file = Some("no".into());
    old.loop_playlist = Some("no".into());
    state = old.clone();
    state.loop_playlist = Some("2".into());
    let looping = changed(Some(&old), &state).unwrap();
    assert_eq!(looping.kind, Kind::LoopMode);
    assert_eq!(looping.english_caption(), "Loop: Playlist");
    old = state.clone();
    state.loop_playlist = Some("1".into());
    assert!(changed(Some(&old), &state).is_none());
    state.loop_file = Some("inf".into());
    assert_eq!(
        changed(Some(&old), &state).unwrap().english_caption(),
        "Loop: File"
    );
}
