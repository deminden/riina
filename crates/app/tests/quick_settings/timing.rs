use super::*;
use std::cell::Cell;

fn slider_point(app: &PlayerWindow, name: &str, fraction: f32) -> LogicalPosition {
    let slider = field(app, name);
    let position = slider.absolute_position();
    let size = slider.size();
    LogicalPosition::new(
        position.x + size.width * fraction,
        position.y + size.height / 2.0,
    )
}

fn drag_press(app: &PlayerWindow, position: LogicalPosition) {
    app.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    flush();
}

fn drag_release(app: &PlayerWindow, position: LogicalPosition) {
    app.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
    flush();
}

#[test]
fn delay_steps_accumulate_across_pending_and_intermediate_observations() {
    let app = player(1);
    let audio = app.global::<PlaybackAudioState>();
    let subtitles = app.global::<PlaybackSubtitleState>();
    subtitles.set_secondary_subtitle_delay_known(true);
    let edits = Rc::new(RefCell::new(Vec::new()));
    let recorded = edits.clone();
    app.global::<PlayerSidebarActions>()
        .on_set_delay(move |lane, value| recorded.borrow_mut().push((lane, value)));

    for (pane, lane, name, step) in [
        (1, DelayLane::Audio, "Audio delay", 0.05),
        (2, DelayLane::PrimarySubtitle, "Subtitle delay", 0.1),
        (
            2,
            DelayLane::SecondarySubtitle,
            "Secondary subtitle delay",
            0.1,
        ),
    ] {
        app.global::<PlayerSidebarState>().set_sidebar(pane);
        subtitles.set_edit_secondary_subtitle(lane == DelayLane::SecondarySubtitle);
        let observe = |value| {
            match lane {
                DelayLane::Audio => audio.set_audio_delay(value),
                DelayLane::PrimarySubtitle => subtitles.set_subtitle_delay(value),
                DelayLane::SecondarySubtitle => subtitles.set_secondary_subtitle_delay(value),
            }
            flush();
        };
        observe(1.0);
        let slider = field(&app, name);
        focus(&app, &slider);
        observe(0.0);
        edits.borrow_mut().clear();

        key(&app, Key::RightArrow);
        key(&app, Key::RightArrow);
        observe(step);
        slider.invoke_accessible_increment_action();
        flush();
        slider.invoke_accessible_decrement_action();
        flush();

        let values = edits.take();
        assert_eq!(values.len(), 4, "{name}");
        for ((actual_lane, value), expected) in
            values
                .into_iter()
                .zip([step, 2.0 * step, 3.0 * step, 2.0 * step])
        {
            assert_eq!(actual_lane, lane);
            assert!(
                (value - expected).abs() < 0.001,
                "{name}: {value} != {expected}"
            );
        }

        // Two older replies can arrive after a change of direction. One repeats
        // the latest requested value but does not complete the sequence.
        observe(2.0 * step);
        observe(3.0 * step);
        key(&app, Key::RightArrow);
        let reversal = edits.take();
        assert_eq!(reversal.len(), 1);
        assert!((reversal[0].1 - 3.0 * step).abs() < 0.001);

        observe(1.0);
        key(&app, Key::LeftArrow);
        i_slint_backend_testing::testing_backend::mock_elapsed_time(751);
        flush();
        key(&app, Key::RightArrow);
        let values = edits.take();
        assert_eq!(values.len(), 2);
        assert!((values[0].1 - (1.0 - step)).abs() < 0.001);
        assert!((values[1].1 - (1.0 + step)).abs() < 0.001);
    }
}

#[test]
fn audio_and_subtitle_delay_drags_preview_then_commit_once_with_lane_steps() {
    let app = player(1);
    let actions = app.global::<PlayerSidebarActions>();
    actions.on_format_delay_preview(|value| format!("{value:.2}").into());
    let subtitles = app.global::<PlaybackSubtitleState>();
    subtitles.set_secondary_subtitle_delay_known(true);
    for (pane, lane, name, preview) in [
        (1, DelayLane::Audio, "Audio delay", "1.20"),
        (2, DelayLane::PrimarySubtitle, "Subtitle delay", "1.00"),
        (
            2,
            DelayLane::SecondarySubtitle,
            "Secondary subtitle delay",
            "1.00",
        ),
    ] {
        app.global::<PlayerSidebarState>().set_sidebar(pane);
        subtitles.set_edit_secondary_subtitle(lane == DelayLane::SecondarySubtitle);
        let changes = Rc::new(RefCell::new(Vec::new()));
        let recorded = changes.clone();
        actions.on_set_delay(move |lane, value| recorded.borrow_mut().push((lane, value)));
        flush();
        drag_press(&app, slider_point(&app, name, 0.43));
        let position = slider_point(&app, name, 0.6165);
        app.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        flush();
        let input = field(&app, &format!("{name} in seconds"));
        assert_eq!(input.accessible_value().as_deref(), Some(preview));
        assert!(changes.borrow().is_empty());
        drag_release(&app, position);
        let changes = changes.borrow();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].0, lane);
        let expected: f32 = preview.parse().unwrap();
        assert!((changes[0].1 - expected).abs() < 0.001);
    }
}

#[test]
fn changing_subtitle_lane_retires_keyboard_and_pointer_drafts() {
    let app = player(2);
    let subtitles = app.global::<PlaybackSubtitleState>();
    subtitles.set_secondary_subtitle_delay_known(true);
    subtitles.set_secondary_subtitle_delay_text("-1".into());
    let submissions = delay_submissions(&app);
    let input = field(&app, "Subtitle delay in seconds");
    focus(&app, &input);
    input.set_accessible_value("3.25");
    let secondary = tab(&app, "Edit secondary subtitle timing and position");
    secondary.mock_single_click(PointerEventButton::Left);
    flush();
    assert!(subtitles.get_edit_secondary_subtitle());
    assert_eq!(secondary.accessible_item_selected(), Some(true));
    assert!(submissions.borrow().is_empty());
    assert_eq!(
        field(&app, "Secondary subtitle delay in seconds")
            .accessible_value()
            .as_deref(),
        Some("-1")
    );
    key(&app, Key::LeftArrow);
    assert!(!subtitles.get_edit_secondary_subtitle());
    key(&app, Key::RightArrow);
    assert!(subtitles.get_edit_secondary_subtitle());

    let slider_commits = Rc::new(Cell::new(0));
    let observed = slider_commits.clone();
    app.global::<PlayerSidebarActions>()
        .on_set_delay(move |_, _| observed.set(observed.get() + 1));
    let position = slider_point(&app, "Secondary subtitle delay", 0.25);
    drag_press(&app, position);
    tab(&app, "Edit primary subtitle timing and position").invoke_accessible_default_action();
    flush();
    drag_release(&app, position);
    assert_eq!(slider_commits.get(), 0);
    let position = slider_point(&app, "Subtitle delay", 0.25);
    drag_press(&app, position);
    app.window().dispatch_event(WindowEvent::PointerExited);
    drag_release(&app, position);
    assert_eq!(slider_commits.get(), 0);

    subtitles.set_subtitle_position_known(true);
    subtitles.set_secondary_subtitle_position_known(true);
    let position_edits = Rc::new(RefCell::new(Vec::new()));
    let observed = position_edits.clone();
    app.global::<PlayerSidebarActions>()
        .on_set_subtitle_position(move |secondary, value| {
            observed.borrow_mut().push((secondary, value))
        });
    flush();
    let position = slider_point(&app, "Subtitle position", 0.5);
    drag_press(&app, position);
    assert_eq!(position_edits.take(), [(false, 50.0)]);
    secondary.invoke_accessible_default_action();
    flush();
    let position = slider_point(&app, "Secondary subtitle position", 0.75);
    app.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    drag_release(&app, position);
    assert!(position_edits.borrow().is_empty());
}

#[test]
fn timing_fields_handle_accessibility_and_keep_playback_keys_out_of_text_edits() {
    let app = player(6);
    let actions = app.global::<PlayerSidebarActions>();
    let speed = Rc::new(RefCell::new(Vec::new()));
    let recorded = speed.clone();
    actions.on_set_speed_text(move |value| {
        recorded.borrow_mut().push(value.to_string());
        riina_core::speed_controls::parse_speed(&value).map_or_else(
            |_| QuickSettingsEdit::default(),
            |speed| QuickSettingsEdit {
                accepted: true,
                display_text: speed.to_string().into(),
            },
        )
    });
    let input = field(&app, "Custom playback speed");
    input.set_accessible_value("2.25");
    assert_eq!(&*speed.borrow(), &["2.25"]);
    app.global::<PlaybackTimelineState>()
        .set_speed_edit_value("2.25".into());
    flush();
    input.set_accessible_value("2.2500000");
    assert_eq!(input.accessible_value().as_deref(), Some("2.25"));
    input.set_accessible_value("bad");
    assert_eq!(input.accessible_value().as_deref(), Some("2.25"));
    input.set_accessible_value("");
    assert_eq!(input.accessible_value().as_deref(), Some("1"));
    assert_eq!(&*speed.borrow(), &["2.25", "2.2500000", "bad", ""]);

    let shortcuts = Rc::new(Cell::new(0));
    let recorded = shortcuts.clone();
    app.global::<PlayerControlActions>()
        .on_dispatch_key_binding(move |text, _, alt, _, _, _| {
            if text == "v" && alt {
                recorded.set(recorded.get() + 1);
            }
            false
        });
    focus(&app, &input);
    for editing in [true, false] {
        app.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Alt.into(),
        });
        key(&app, "v");
        app.window().dispatch_event(WindowEvent::KeyReleased {
            text: Key::Alt.into(),
        });
        assert_eq!(shortcuts.get(), u32::from(!editing));
        if editing {
            key(&app, Key::Escape);
        }
    }
}

#[test]
fn numeric_editing_keeps_its_draft_while_a_modified_player_shortcut_runs()
-> Result<(), Box<dyn std::error::Error>> {
    // The shared menu projects Mirror from the same row as the native menu.
    const MIRROR_SHORTCUT: usize = 58;
    let app = player(6);
    app.set_native_video(false);
    app.set_reflection_known(true);
    let mut bindings = vec![MenuShortcutRow::default(); MIRROR_SHORTCUT + 1];
    bindings[MIRROR_SHORTCUT].shortcut = slint::Keys::from_parts(["2"])?;
    app.set_menu_shortcuts(slint::ModelRc::new(slint::VecModel::from(bindings)));
    let mirrors = Rc::new(Cell::new(0));
    let observed = mirrors.clone();
    app.global::<PlayerMenuActions>()
        .on_toggle_video_reflection(move |_| observed.set(observed.get() + 1));
    flush();
    key(&app, "2");
    assert_eq!(mirrors.get(), 1);

    let screenshots = Rc::new(Cell::new(0));
    let observed = screenshots.clone();
    app.global::<PlayerControlActions>()
        .on_dispatch_key_binding(move |text, control, alt, shift, meta, _| {
            if text == "s" && control && !alt && !shift && !meta {
                observed.set(observed.get() + 1);
                return true;
            }
            false
        });
    let edits = Rc::new(Cell::new(0));
    let observed = edits.clone();
    app.global::<PlayerSidebarActions>()
        .on_set_speed_text(move |value| {
            observed.set(observed.get() + 1);
            QuickSettingsEdit {
                accepted: true,
                display_text: value,
            }
        });
    let input = field(&app, "Custom playback speed");
    focus(&app, &input);
    input.set_accessible_value("2.25");
    move_caret_to_end(&app);
    key(&app, "2");
    assert_eq!(input.accessible_value().as_deref(), Some("2.252"));
    assert_eq!(mirrors.get(), 1);
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    key(&app, "s");
    app.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    assert_eq!(screenshots.get(), 1);
    assert_eq!(edits.get(), 0);
    assert_eq!(input.accessible_value().as_deref(), Some("2.252"));
    key(&app, Key::Escape);
    assert_eq!(input.accessible_value().as_deref(), Some("1"));
    assert_eq!(edits.get(), 0);
    key(&app, "2");
    assert_eq!(mirrors.get(), 2);
    Ok(())
}

#[test]
fn numeric_editors_pass_the_menu_key_and_unused_control_alt_chords() {
    let app = player(6);
    app.set_native_video(true);
    let actions = Rc::new(RefCell::new(Vec::new()));
    let controls = app.global::<PlayerControlActions>();
    let observed = actions.clone();
    controls.on_open_application_menu(move || observed.borrow_mut().push("menu"));
    let observed = actions.clone();
    controls.on_dispatch_key_binding(move |text, control, alt, shift, meta, repeat| {
        if text == "8" && control && alt && !shift && !meta && !repeat {
            observed.borrow_mut().push("profile");
            return true;
        }
        false
    });

    let input = field(&app, "Custom playback speed");
    focus(&app, &input);
    input.set_accessible_value("2.25");
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::F10.into(),
    });
    assert!(actions.borrow().is_empty());
    app.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::F10.into(),
    });
    assert_eq!(actions.take(), ["menu"]);

    for modifier in [Key::Control, Key::Alt] {
        app.window().dispatch_event(WindowEvent::KeyPressed {
            text: modifier.into(),
        });
    }
    key(&app, "8");
    for modifier in [Key::Alt, Key::Control] {
        app.window().dispatch_event(WindowEvent::KeyReleased {
            text: modifier.into(),
        });
    }
    assert_eq!(actions.take(), ["profile"]);
    assert_eq!(input.accessible_value().as_deref(), Some("2.25"));

    // Ctrl+A still selects the editor's draft. A separate AltGr key can
    // enter text without executing the Ctrl+Alt profile binding.
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    key(&app, "a");
    app.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::AltGr.into(),
    });
    key(&app, "8");
    app.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::AltGr.into(),
    });
    assert!(actions.borrow().is_empty());
    assert_eq!(input.accessible_value().as_deref(), Some("8"));
    key(&app, Key::Escape);
    assert_eq!(input.accessible_value().as_deref(), Some("1"));
}

#[test]
fn disappearing_speed_and_delay_resets_hand_focus_back_to_their_slider() {
    let app = player(6);
    let timeline = app.global::<PlaybackTimelineState>();
    timeline.set_speed_value(2.0);
    timeline.set_speed_slider_position(8.0);
    let edits = Rc::new(RefCell::new(Vec::new()));
    let recorded = edits.clone();
    let actions = app.global::<PlayerSidebarActions>();
    actions.on_set_speed_slider(move |value| recorded.borrow_mut().push(value));
    let weak = app.as_weak();
    app.global::<PlayerMenuActions>().on_reset_speed(move || {
        let window = weak.upgrade().unwrap();
        let timeline = window.global::<PlaybackTimelineState>();
        timeline.set_speed_value(1.0);
        timeline.set_speed_slider_position(8.0);
    });
    flush();
    button(&app, "Reset playback speed").invoke_accessible_default_action();
    i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
    flush();
    let speed = field(&app, "Playback speed");
    assert!(speed.absolute_position().y > 240.0);
    app.window().set_size(LogicalSize::new(720.0, 240.0));
    flush();
    assert_control_in_settings_viewport(&app, &speed);
    key(&app, Key::RightArrow);
    assert_eq!(edits.take(), [9.0]);
    app.window().set_size(LogicalSize::new(1000.0, 900.0));
    flush();

    let subtitles = app.global::<PlaybackSubtitleState>();
    subtitles.set_secondary_subtitle_delay_known(true);
    for (pane, secondary, reset, lane, expected) in [
        (1, false, "Reset audio delay", DelayLane::Audio, 0.05),
        (
            2,
            false,
            "Reset subtitle delay",
            DelayLane::PrimarySubtitle,
            0.1,
        ),
        (
            2,
            true,
            "Reset secondary subtitle delay",
            DelayLane::SecondarySubtitle,
            0.1,
        ),
    ] {
        app.global::<PlayerSidebarState>().set_sidebar(pane);
        subtitles.set_edit_secondary_subtitle(secondary);
        app.global::<PlaybackAudioState>().set_audio_delay(1.0);
        subtitles.set_subtitle_delay(1.0);
        subtitles.set_secondary_subtitle_delay(1.0);
        let weak = app.as_weak();
        app.global::<PlayerMenuActions>()
            .on_reset_audio_delay(move || {
                weak.upgrade()
                    .unwrap()
                    .global::<PlaybackAudioState>()
                    .set_audio_delay(0.0);
            });
        let weak = app.as_weak();
        app.global::<PlayerMenuActions>()
            .on_reset_subtitle_delay(move || {
                weak.upgrade()
                    .unwrap()
                    .global::<PlaybackSubtitleState>()
                    .set_subtitle_delay(0.0);
            });
        let values = Rc::new(RefCell::new(Vec::new()));
        let recorded = values.clone();
        let weak = app.as_weak();
        actions.on_set_delay(move |lane, value| {
            recorded.borrow_mut().push((lane, value));
            if lane == DelayLane::SecondarySubtitle && value == 0.0 {
                weak.upgrade()
                    .unwrap()
                    .global::<PlaybackSubtitleState>()
                    .set_secondary_subtitle_delay(0.0);
            }
        });
        flush();
        button(&app, reset).invoke_accessible_default_action();
        flush();
        values.borrow_mut().clear();
        key(&app, Key::RightArrow);
        assert_eq!(values.take(), [(lane, expected)]);
    }
}

#[test]
fn accessible_actions_reveal_their_pane_and_leave_modified_keys_to_the_player() {
    let app = player(1);
    let menu = app.global::<PlayerMenuActions>();
    let opened = Rc::new(Cell::new(0));
    let recorded = opened.clone();
    menu.on_find_online_subtitles(move || recorded.set(recorded.get() + 1));
    let loaded = Rc::new(Cell::new(0));
    let recorded = loaded.clone();
    menu.on_browse_files(move |_| recorded.set(recorded.get() + 1));
    let shortcuts = Rc::new(Cell::new(0));
    let recorded = shortcuts.clone();
    app.global::<PlayerControlActions>()
        .on_dispatch_key_binding(move |text, _, alt, _, _, _| {
            if alt
                && (text == slint::SharedString::from(Key::Return)
                    || text == slint::SharedString::from(Key::DownArrow))
            {
                recorded.set(recorded.get() + 1);
                true
            } else {
                false
            }
        });
    let alt_key = |text| {
        app.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Alt.into(),
        });
        key(&app, text);
        app.window().dispatch_event(WindowEvent::KeyReleased {
            text: Key::Alt.into(),
        });
        flush();
    };
    button(&app, "Load external audio").invoke_accessible_default_action();
    alt_key(Key::Return);
    assert_eq!(loaded.get(), 1);
    button(&app, "Equalizer profile: Manual").invoke_accessible_default_action();
    flush();
    key(&app, Key::Escape);
    alt_key(Key::DownArrow);
    assert_eq!(shortcuts.get(), 2);

    app.window().set_size(LogicalSize::new(400.0, 280.0));
    app.global::<PlayerSidebarState>().set_sidebar(2);
    flush();
    let search = button(&app, "Search online subtitles");
    search.invoke_accessible_default_action();
    i_slint_backend_testing::testing_backend::mock_elapsed_time(2);
    flush();
    let top = search.absolute_position().y;
    assert!(
        top >= 0.0 && top + search.size().height <= 280.0,
        "Search at {top}"
    );
    alt_key(Key::Return);
    assert_eq!(opened.get(), 1);
    key(&app, Key::Return);
    assert_eq!(opened.get(), 2);
    assert_eq!(shortcuts.get(), 3);
    app.set_loaded(false);
    flush();
    search.invoke_accessible_default_action();
    assert_eq!(opened.get(), 2);
}
