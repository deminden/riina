use super::*;
use i_slint_backend_testing::{AccessibleRole, testing_backend::mock_elapsed_time};
use slint::{Model, ModelRc, VecModel};
use std::cell::Cell;

#[test]
fn speed_steps_survive_rounded_replies_and_a_reset_pending_at_the_engine() {
    let app = player(6);
    let timeline = app.global::<PlaybackTimelineState>();
    timeline.set_speed_value(0.36);
    timeline.set_speed_slider_position(2.0);
    let edits = Rc::new(RefCell::new(Vec::new()));
    let recorded = edits.clone();
    app.global::<PlayerSidebarActions>()
        .on_set_speed_slider(move |value| recorded.borrow_mut().push(value));
    let slider = field(&app, "Playback speed");
    focus(&app, &slider);
    mock_elapsed_time(751);
    flush();
    edits.borrow_mut().clear();

    key(&app, Key::RightArrow);
    key(&app, Key::LeftArrow);
    let rounded_reply = riina_core::speed_controls::slider_position(0.43) as f32;
    assert!(rounded_reply > 3.0);
    timeline.set_speed_slider_position(rounded_reply);
    flush();
    slider.invoke_accessible_increment_action();
    flush();
    assert_eq!(edits.take(), [3.0, 2.0, 3.0]);

    timeline.set_speed_value(4.0);
    timeline.set_speed_slider_position(16.0);
    let resets = Rc::new(Cell::new(0));
    let recorded = resets.clone();
    app.global::<PlayerMenuActions>()
        .on_reset_speed(move || recorded.set(recorded.get() + 1));
    flush();
    button(&app, "Reset playback speed").invoke_accessible_default_action();
    flush();
    key(&app, Key::RightArrow);
    assert_eq!(resets.get(), 1);
    assert_eq!(edits.take(), [9.0]);
}

#[test]
fn subtitle_scale_steps_continue_from_reset_before_the_reply_and_rebase_on_external_changes() {
    let app = player(2);
    let subtitles = app.global::<PlaybackSubtitleState>();
    subtitles.set_subtitle_text_style_available(true);
    subtitles.set_subtitle_scale_known(true);
    subtitles.set_subtitle_scale_slider(1.5);
    let edits = Rc::new(RefCell::new(Vec::new()));
    let recorded = edits.clone();
    app.global::<PlayerMenuActions>()
        .on_set_subtitle_scale_slider(move |value| recorded.borrow_mut().push(value));
    flush();
    button(&app, "Reset subtitle text scale").invoke_accessible_default_action();
    flush();
    key(&app, Key::RightArrow);
    key(&app, Key::RightArrow);
    subtitles.set_subtitle_scale_slider(0.05);
    flush();
    field(&app, "Subtitle text scale").invoke_accessible_decrement_action();
    flush();
    assert_eq!(edits.take(), [0.0, 0.05, 0.10, 0.05]);

    subtitles.set_subtitle_scale_slider(-0.9);
    flush();
    key(&app, Key::RightArrow);
    assert_eq!(edits.take(), [-0.85]);
}

#[test]
fn subtitle_position_steps_follow_the_active_lane_through_delayed_observations() {
    let app = player(2);
    let subtitles = app.global::<PlaybackSubtitleState>();
    subtitles.set_subtitle_position_known(true);
    subtitles.set_secondary_subtitle_position_known(true);
    subtitles.set_subtitle_position(60.0);
    subtitles.set_secondary_subtitle_position(112.0);
    let edits = Rc::new(RefCell::new(Vec::new()));
    let recorded = edits.clone();
    app.global::<PlayerSidebarActions>()
        .on_set_subtitle_position(move |secondary, value| {
            recorded.borrow_mut().push((secondary, value))
        });
    flush();
    let primary_position = field(&app, "Subtitle position");
    focus(&app, &primary_position);
    mock_elapsed_time(751);
    flush();
    edits.borrow_mut().clear();

    key(&app, Key::RightArrow);
    key(&app, Key::RightArrow);
    subtitles.set_subtitle_position(61.0);
    flush();
    primary_position.invoke_accessible_increment_action();
    primary_position.invoke_accessible_decrement_action();
    flush();
    assert_eq!(
        edits.take(),
        [(false, 61.0), (false, 62.0), (false, 63.0), (false, 62.0)]
    );
    subtitles.set_subtitle_position(62.0);
    flush();
    subtitles.set_subtitle_position(63.0);
    flush();
    key(&app, Key::LeftArrow);
    assert_eq!(edits.take(), [(false, 61.0)]);

    let secondary = tab(&app, "Edit secondary subtitle timing and position");
    secondary.invoke_accessible_default_action();
    flush();
    assert_eq!(secondary.accessible_item_selected(), Some(true));
    let secondary_position = field(&app, "Secondary subtitle position");
    secondary_position.invoke_accessible_decrement_action();
    secondary_position.invoke_accessible_decrement_action();
    flush();
    assert_eq!(edits.take(), [(true, 99.0), (true, 98.0)]);
}

#[test]
fn audio_equalizer_steps_keep_their_band_and_outlast_older_gain_observations() {
    let app = player(1);
    let audio = app.global::<PlaybackAudioState>();
    let values = Rc::new(VecModel::from(vec![0.0; 10]));
    audio.set_audio_equalizer_values(ModelRc::from(values.clone()));
    let edits = Rc::new(RefCell::new(Vec::new()));
    let recorded = edits.clone();
    app.global::<PlayerSidebarActions>()
        .on_set_audio_equalizer(move |band, value| recorded.borrow_mut().push((band, value)));
    flush();
    let bass = field(&app, "32 Hz equalizer gain");
    focus(&app, &bass);
    mock_elapsed_time(751);
    flush();
    edits.borrow_mut().clear();

    key(&app, Key::UpArrow);
    key(&app, Key::UpArrow);
    values.set_row_data(0, 0.1);
    flush();
    bass.invoke_accessible_increment_action();
    bass.invoke_accessible_decrement_action();
    flush();
    let check = |expected: &[(i32, f32)]| {
        let actual = edits.take();
        assert_eq!(actual.len(), expected.len(), "{actual:?}");
        for ((band, gain), (expected_band, expected_gain)) in actual.into_iter().zip(expected) {
            assert_eq!(band, *expected_band);
            assert!(
                (gain - expected_gain).abs() < 0.001,
                "{gain} vs {expected_gain}"
            );
        }
    };
    check(&[(0, 0.1), (0, 0.2), (0, 0.3), (0, 0.2)]);

    values.set_row_data(0, 0.2);
    flush();
    values.set_row_data(0, 0.3);
    flush();
    key(&app, Key::DownArrow);
    check(&[(0, 0.1)]);

    values.set_row_data(0, 4.0);
    values.set_row_data(9, -3.0);
    flush();
    key(&app, Key::UpArrow);
    field(&app, "16k Hz equalizer gain").invoke_accessible_decrement_action();
    flush();
    check(&[(0, 4.1), (9, -3.1)]);
}

#[test]
fn all_video_equalizer_resets_keep_steps_with_the_correct_band() {
    let app = player(6);
    let video = app.global::<PlaybackVideoState>();
    let values = Rc::new(VecModel::from(vec![20, -5, 15, 25, -9]));
    video.set_video_equalizer_values(ModelRc::from(values.clone()));
    video.set_video_equalizer_known(ModelRc::new(VecModel::from(vec![true; 5])));
    let edits = Rc::new(RefCell::new(Vec::new()));
    let recorded = edits.clone();
    app.global::<PlayerSidebarActions>()
        .on_set_video_equalizer(move |band, value| recorded.borrow_mut().push((band, value)));
    flush();

    for (index, name) in ["Brightness", "Contrast", "Saturation", "Gamma", "Hue"]
        .into_iter()
        .enumerate()
    {
        let band = i32::try_from(index).unwrap();
        button(&app, &format!("Reset {name}")).invoke_accessible_default_action();
        flush();
        key(&app, Key::RightArrow);
        key(&app, Key::RightArrow);
        values.set_row_data(index, 1);
        flush();
        ElementHandle::find_by_accessible_label(&app, name)
            .find(|element| element.accessible_role() == Some(AccessibleRole::Slider))
            .unwrap()
            .invoke_accessible_increment_action();
        flush();
        assert_eq!(
            edits.take(),
            [(band, 0.0), (band, 1.0), (band, 2.0), (band, 3.0)]
        );
        values.set_row_data(index, 35);
        flush();
        key(&app, Key::RightArrow);
        assert_eq!(edits.take(), [(band, 36.0)]);
    }
}
