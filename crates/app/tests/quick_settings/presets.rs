use super::*;

fn install_video_presets(app: &PlayerWindow) -> PlaybackVideoState<'_> {
    let video = app.global::<PlaybackVideoState>();
    video.set_video_aspect_known(true);
    video.set_video_crop_known(true);
    video.set_video_rotation_known(true);
    video.set_video_aspect_presets(slint::ModelRc::new(slint::VecModel::from(
        riina_core::video_controls::ASPECT_PRESETS
            .map(slint::SharedString::from)
            .to_vec(),
    )));
    video.set_video_crop_presets(slint::ModelRc::new(slint::VecModel::from(
        ["None", "4:3", "16:9", "16:10", "21:9", "5:4", "Custom"]
            .map(slint::SharedString::from)
            .to_vec(),
    )));
    video.set_video_crop_index(0);
    video.set_video_rotation_index(0);
    video
}

#[expect(
    clippy::unwrap_used,
    reason = "The Aspect Ratio rail is part of the focus visibility test"
)]
fn assert_visible_in_aspect_rail(app: &PlayerWindow, control: &ElementHandle) {
    let rail = ElementHandle::find_by_element_id(app, "VideoControls::aspect-scroll")
        .next()
        .unwrap();
    let left = rail.absolute_position().x;
    let right = left + rail.size().width - 12.0;
    let control_left = control.absolute_position().x;
    assert!(control_left >= left - 0.1 && control_left + control.size().width <= right + 0.1);
    assert_control_in_settings_viewport(app, control);
}

#[test]
fn video_preset_and_decode_actions_respect_the_player_prompt() {
    let app = player(6);
    let video = install_video_presets(&app);
    video.set_hardware_decoding_known(true);
    video.set_hdr_display_active(true);
    video.set_hdr_source_detected(true);

    let changes = Rc::new(RefCell::new(Vec::new()));
    let actions = app.global::<PlayerSidebarActions>();
    let seen = changes.clone();
    actions.on_set_video_aspect(move |ratio| seen.borrow_mut().push(ratio.to_string()));
    let seen = changes.clone();
    actions.on_set_hardware_decoding(move |enabled| {
        seen.borrow_mut().push(format!("hardware={enabled}"))
    });
    let seen = changes.clone();
    actions.on_set_hdr_enabled(move |enabled| seen.borrow_mut().push(format!("hdr={enabled}")));
    flush();

    let aspect = button(&app, "Aspect ratio 16:9");
    let hardware = element_with_role(&app, "Hardware Decoding", AccessibleRole::Switch);
    let hdr = element_with_role(&app, "HDR", AccessibleRole::Switch);
    let dialog = app.global::<PlayerDialogState>();
    dialog.set_jump_time_dialog_visible(true);
    flush();
    for control in [&aspect, &hardware, &hdr] {
        assert_eq!(control.accessible_enabled(), Some(false));
        control.invoke_accessible_default_action();
    }
    flush();
    assert!(changes.borrow().is_empty());
    assert!(dialog.get_jump_time_dialog_visible());

    key(&app, Key::Escape);
    for control in [&aspect, &hardware, &hdr] {
        assert_eq!(control.accessible_enabled(), Some(true));
        control.invoke_accessible_default_action();
    }
    flush();
    assert_eq!(&*changes.borrow(), &["16:9", "hardware=true", "hdr=false"]);
}

#[test]
fn video_rails_reveal_focus_and_keep_one_tab_stop_per_group() {
    let app = player(6);
    app.window().set_size(LogicalSize::new(335.0, 700.0));
    let video = install_video_presets(&app);
    let actions = app.global::<PlayerSidebarActions>();
    let aspects = Rc::new(RefCell::new(Vec::new()));
    let recorded = aspects.clone();
    actions.on_set_video_aspect(move |value| recorded.borrow_mut().push(value));
    let crops = Rc::new(RefCell::new(Vec::new()));
    let recorded = crops.clone();
    actions.on_set_video_crop(move |value| recorded.borrow_mut().push(value));
    let rotations = Rc::new(RefCell::new(Vec::new()));
    let recorded = rotations.clone();
    actions.on_set_video_rotation(move |value| recorded.borrow_mut().push(value));
    let playback_keys = Rc::new(std::cell::Cell::new(0));
    let received = playback_keys.clone();
    app.global::<PlayerControlActions>()
        .on_dispatch_key_binding(move |_, _, _, _, _, _| {
            received.set(received.get() + 1);
            false
        });
    i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
    flush();

    focus(&app, &tab(&app, "Video"));
    key(&app, Key::Tab);
    playback_keys.set(0);
    // Engine observations can lag a keyboard repeat without stalling traversal.
    key(&app, Key::RightArrow);
    key(&app, Key::RightArrow);
    key(&app, Key::End);
    key(&app, Key::RightArrow);
    video.set_video_aspect_index(5);
    app.window().set_size(LogicalSize::new(285.0, 180.0));
    flush();
    assert_visible_in_aspect_rail(&app, &button(&app, "Aspect ratio 5:4"));
    assert_eq!(
        aspects.borrow().len(),
        3,
        "Resize must keep the cursor without selecting again"
    );
    key(&app, Key::LeftArrow);
    assert_eq!(playback_keys.get(), 0);
    assert_eq!(
        &*aspects.borrow(),
        &["4:3".into(), "16:9".into(), "5:4".into(), "21:9".into()] as &[slint::SharedString]
    );

    app.window().set_size(LogicalSize::new(335.0, 700.0));
    flush();

    // The selected preset can be after the cursor while mpv is catching up.
    key(&app, Key::Tab);
    let custom = field(&app, "Custom aspect ratio");
    assert!(custom.absolute_position().x + custom.size().width <= 335.5);
    video.set_video_custom_aspect("2.35:1".into());
    flush();
    assert_eq!(custom.accessible_value().as_deref(), Some("2.35:1"));
    custom.set_accessible_value("2.39:1");
    video.set_video_custom_aspect("1.85:1".into());
    flush();
    app.window().set_size(LogicalSize::new(285.0, 145.0));
    flush();
    assert_visible_in_aspect_rail(&app, &custom);
    assert_eq!(custom.accessible_value().as_deref(), Some("2.39:1"));
    key(&app, Key::Escape);
    assert_eq!(custom.accessible_value().as_deref(), Some("1.85:1"));
    assert_eq!(aspects.borrow().len(), 4, "Escape must not submit an edit");

    app.window().set_size(LogicalSize::new(335.0, 700.0));
    flush();
    focus(&app, &custom);
    custom.set_accessible_value("2.39:1");
    key(&app, Key::Tab);
    assert_eq!(
        aspects.borrow().last().map(|value| value.as_str()),
        Some("2.39:1")
    );
    assert_eq!(aspects.borrow().len(), 5);
    key(&app, Key::End);
    assert!(crops.borrow().is_empty(), "Custom Crop requires activation");
    key(&app, Key::Return);
    assert_eq!(&*crops.borrow(), &[6]);
    key(&app, Key::LeftArrow);
    assert_eq!(&*crops.borrow(), &[6, 5]);

    key(&app, Key::Tab);
    key(&app, Key::End);
    key(&app, Key::RightArrow);
    key(&app, Key::Home);
    assert_eq!(&*rotations.borrow(), &[270, 0]);
}

#[test]
fn video_rail_chevrons_return_to_the_first_preset_without_selecting() {
    let app = player(6);
    app.window().set_size(LogicalSize::new(335.0, 700.0));
    install_video_presets(&app);
    let actions = app.global::<PlayerSidebarActions>();
    actions.on_set_video_aspect(|value| panic!("Scrolling selected aspect {value}"));
    actions.on_set_video_crop(|value| panic!("Scrolling selected crop {value}"));
    flush();

    for label in ["Aspect ratio Default", "Crop None"] {
        let preset = field(&app, label);
        let start = preset.absolute_position();
        let arrow = |hint| {
            ElementHandle::find_by_accessible_label(&app, hint)
                .find(|candidate| (candidate.absolute_position().y - start.y).abs() <= 1.0)
                .unwrap_or_else(|| panic!("missing {hint} beside {label}"))
        };
        let forward = arrow("Scroll to more choices");
        assert_eq!(forward.accessible_enabled(), Some(true));
        forward.invoke_accessible_default_action();
        flush();
        assert!(preset.absolute_position().x < start.x - 20.0);

        let back = arrow("Scroll to earlier choices");
        assert_eq!(back.accessible_enabled(), Some(true));
        back.invoke_accessible_default_action();
        flush();
        assert!((preset.absolute_position().x - start.x).abs() < 1.0);
        assert_eq!(
            arrow("Scroll to more choices").accessible_enabled(),
            Some(true)
        );
    }
}

#[test]
fn wheel_scrolls_the_aspect_rail_over_the_custom_field_and_the_presets() {
    let app = player(6);
    app.window().set_size(LogicalSize::new(335.0, 700.0));
    install_video_presets(&app);
    let actions = app.global::<PlayerSidebarActions>();
    actions.on_set_video_aspect(|value| panic!("Wheel unexpectedly selected {value}"));
    flush();

    focus(&app, &tab(&app, "Video"));
    key(&app, Key::Tab);
    key(&app, Key::Tab);
    let custom = field(&app, "Custom aspect ratio");
    let initial = custom.absolute_position();
    let pointer = LogicalPosition::new(
        initial.x + custom.size().width / 2.0,
        initial.y + custom.size().height / 2.0,
    );
    let wheel = |delta_x, delta_y| {
        app.window().dispatch_event(WindowEvent::PointerScrolled {
            position: pointer,
            delta_x,
            delta_y,
        });
        flush();
        i_slint_backend_testing::testing_backend::mock_elapsed_time(500);
        flush();
    };
    wheel(0.0, 65.0);
    let shifted = custom.absolute_position();
    assert!(shifted.x > initial.x + 20.0);
    assert!((shifted.y - initial.y).abs() < 0.1);

    wheel(-65.0, 0.0);
    let returned = custom.absolute_position();
    assert!((returned.x - initial.x).abs() < 1.0);
    assert!((returned.y - initial.y).abs() < 0.1);
}

#[test]
fn subtitle_size_menu_commits_once_and_keeps_engine_owned_values() {
    let app = player(2);
    let subtitles = app.global::<PlaybackSubtitleState>();
    subtitles.set_subtitle_text_style_available(true);
    subtitles.set_subtitle_font_size(68.5);
    subtitles.set_subtitle_font_size_known(true);
    subtitles.set_subtitle_outline_size(0.75);
    let changes = Rc::new(RefCell::new(Vec::new()));
    let recorded = changes.clone();
    app.global::<PlayerSidebarActions>()
        .on_set_subtitle_font_size(move |value| recorded.borrow_mut().push((false, value)));
    let recorded = changes.clone();
    app.global::<PlayerSidebarActions>()
        .on_set_subtitle_outline_size(move |value| recorded.borrow_mut().push((true, value)));
    let menu_keys = Rc::new(std::cell::Cell::new(0));
    let received = menu_keys.clone();
    app.global::<PlayerMenuActions>()
        .on_toggle_fullscreen(move || received.set(received.get() + 1));
    let shortcuts = Rc::new(std::cell::Cell::new(0));
    let received = shortcuts.clone();
    app.global::<PlayerControlActions>()
        .on_dispatch_key_binding(move |text, control, _, _, _, _| {
            let down: slint::SharedString = Key::DownArrow.into();
            let handled = control && text == down;
            if handled {
                received.set(received.get() + 1);
            }
            handled
        });
    flush();
    let font_size = field(&app, "Subtitle font size");
    let outline_width = field(&app, "Subtitle outline width");
    assert_eq!(font_size.accessible_value().as_deref(), Some("68.5"));
    assert_eq!(outline_width.accessible_value().as_deref(), Some("—"));
    outline_width.invoke_accessible_default_action();
    assert!(changes.borrow().is_empty());

    font_size.invoke_accessible_default_action();
    i_slint_backend_testing::testing_backend::mock_elapsed_time(1);
    key(&app, Key::DownArrow);
    key(&app, Key::Escape);
    assert!(changes.borrow().is_empty());
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    key(&app, Key::DownArrow);
    app.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    assert_eq!(shortcuts.get(), 1);
    key(&app, " ");
    i_slint_backend_testing::testing_backend::mock_elapsed_time(1);
    key(&app, Key::DownArrow);
    key(&app, Key::Return);
    assert_eq!(&*changes.borrow(), &[(false, 25.0)]);
    assert_eq!(font_size.accessible_value().as_deref(), Some("68.5"));
    assert_eq!(menu_keys.get(), 0);

    subtitles.set_edit_secondary_subtitle(true);
    subtitles.set_subtitle_font_size(25.0);
    subtitles.set_subtitle_outline_size_known(true);
    flush();
    assert_eq!(font_size.accessible_value().as_deref(), Some("25"));
    assert_eq!(outline_width.accessible_value().as_deref(), Some("0.75"));
    outline_width.invoke_accessible_default_action();
    i_slint_backend_testing::testing_backend::mock_elapsed_time(1);
    key(&app, Key::DownArrow);
    key(&app, Key::DownArrow);
    key(&app, Key::Return);
    assert_eq!(&*changes.borrow(), &[(false, 25.0), (true, 0.25)]);
    assert_eq!(outline_width.accessible_value().as_deref(), Some("0.75"));

    app.window().set_size(LogicalSize::new(285.0, 310.0));
    focus(&app, &tab(&app, "Subtitles"));
    key(&app, Key::Tab);
    outline_width.invoke_accessible_default_action();
    flush();
    let position = outline_width.absolute_position();
    let size = outline_width.size();
    assert!(position.y >= 0.0 && position.y + size.height <= 310.0);
    assert!(position.x >= 0.0 && position.x + size.width <= 285.5);
    key(&app, Key::Escape);
    assert_eq!(changes.borrow().len(), 2);
}
