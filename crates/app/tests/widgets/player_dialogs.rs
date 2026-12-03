use super::*;

#[test]
fn player_entry_dialogs_focus_the_field_and_keep_keyboard_actions() {
    let app = player(0);
    let dialog = app.global::<riina_ui::PlayerDialogState>();
    let submitted_time = Rc::new(RefCell::new(None));
    let time = submitted_time.clone();
    dialog.on_jump_to_time(move |value| *time.borrow_mut() = Some(value.to_string()));
    dialog.set_jump_time_draft("02:05.469".into());
    dialog.set_jump_time_dialog_visible(true);
    flush();
    assert!(dialog.get_dialog_open());
    app.global::<PlayerControlsState>()
        .set_controls_visible(false);
    flush();
    app.set_loaded(false);
    flush();
    app.set_loaded(true);
    flush();
    key(&app, "2");
    key(&app, "0");
    assert_eq!(dialog.get_jump_time_draft(), "20");
    key(&app, Key::Return);
    assert_eq!(submitted_time.borrow().as_deref(), Some("20"));
    submitted_time.take();
    key(&app, Key::Backtab);
    key(&app, " ");
    assert_eq!(submitted_time.borrow().as_deref(), Some("20"));
    key(&app, Key::Tab);
    key(&app, Key::Tab);
    key(&app, Key::Return);
    assert!(!dialog.get_jump_time_dialog_visible());
    submitted_time.take();

    dialog.set_jump_time_dialog_visible(true);
    flush();
    button(&app, "OK").invoke_accessible_default_action();
    flush();
    assert_eq!(submitted_time.borrow().as_deref(), Some("20"));
    key(&app, Key::Escape);
    assert!(!dialog.get_jump_time_dialog_visible());

    let submitted_url = Rc::new(RefCell::new(None));
    let url = submitted_url.clone();
    app.global::<riina_ui::PlayerDialogState>()
        .on_append_playlist_url(move |value| {
            *url.borrow_mut() = Some(value.to_string());
            true
        });
    app.global::<riina_ui::PlayerDialogState>()
        .set_url_dialog_visible(true);
    flush();
    assert!(
        app.global::<riina_ui::PlayerDialogState>()
            .get_dialog_open()
    );
    key(&app, "x");
    assert_eq!(
        app.global::<riina_ui::PlayerDialogState>()
            .get_url_dialog_draft(),
        "x"
    );
    key(&app, Key::Return);
    assert_eq!(submitted_url.borrow().as_deref(), Some("x"));
    assert!(
        !app.global::<riina_ui::PlayerDialogState>()
            .get_dialog_open()
    );
}

#[test]
fn player_entry_prompt_blocks_both_widths_of_the_player_menu_strip() {
    let app = player(0);
    app.set_native_video(false);
    app.set_player_menu_labels(slint::ModelRc::new(slint::VecModel::from(
        [
            "Riina",
            "File",
            "Edit",
            "Playback",
            "Video",
            "Audio",
            "Subtitles",
            "Plugins",
            "Window",
            "Help",
        ]
        .map(slint::SharedString::from)
        .to_vec(),
    )));
    let opened = Rc::new(std::cell::Cell::new(0));
    let recorded = opened.clone();
    app.on_open_player_menu(move |_, _, _| recorded.set(recorded.get() + 1));
    let dialog = app.global::<PlayerDialogState>();
    for (index, (width, label)) in [(1_200.0, "Playback"), (300.0, "Menu")]
        .into_iter()
        .enumerate()
    {
        app.window().set_size(LogicalSize::new(width, 420.0));
        dialog.set_jump_time_dialog_visible(true);
        flush();
        let menu = button(&app, label);
        assert_eq!(menu.accessible_enabled(), Some(false));
        menu.mock_single_click(PointerEventButton::Left);
        menu.invoke_accessible_default_action();
        flush();
        assert_eq!(opened.get(), index);
        assert!(dialog.get_jump_time_dialog_visible());

        key(&app, Key::Escape);
        assert_eq!(menu.accessible_enabled(), Some(true));
        menu.invoke_accessible_default_action();
        flush();
        assert_eq!(opened.get(), index + 1);
    }
}

#[test]
fn player_entry_dialogs_block_accessible_actions_on_covered_controls() {
    let app = player(1);
    connect_settings_tabs(&app);
    let timeline = app.global::<PlaybackTimelineState>();
    timeline.set_duration(100.0);
    timeline.set_seekable(true);
    app.global::<PlaybackAudioState>()
        .set_has_active_audio_track(true);
    let transport_calls = Rc::new(std::cell::Cell::new(0));
    let recorded = transport_calls.clone();
    app.global::<PlayerMenuActions>()
        .on_toggle_pause(move || recorded.set(recorded.get() + 1));
    let volume_changes = Rc::new(RefCell::new(Vec::new()));
    let recorded = volume_changes.clone();
    app.global::<PlayerControlActions>()
        .on_set_volume(move |value| recorded.borrow_mut().push(value));
    let seek_requests = Rc::new(RefCell::new(Vec::new()));
    let recorded = seek_requests.clone();
    app.global::<PlayerControlActions>()
        .on_seek_timeline(move |value| recorded.borrow_mut().push(value));
    flush();

    let play = button(&app, "Play");
    let volume = element_with_role(&app, "Volume", AccessibleRole::Slider);
    let position = element_with_role(&app, "Playback position", AccessibleRole::Slider);
    let video = tab(&app, "Video");
    let sidebar = app.global::<PlayerSidebarState>();
    let dialog = app.global::<PlayerDialogState>();

    for open in [
        PlayerDialogState::set_jump_time_dialog_visible,
        PlayerDialogState::set_url_dialog_visible,
    ] {
        open(&dialog, true);
        flush();
        for control in [&play, &volume, &position, &video] {
            assert_eq!(control.accessible_enabled(), Some(false));
        }
        play.invoke_accessible_default_action();
        volume.set_accessible_value("78");
        position.set_accessible_value("40");
        video.invoke_accessible_default_action();
        flush();
        assert_eq!(transport_calls.get(), 0);
        assert!(volume_changes.borrow().is_empty());
        assert!(seek_requests.borrow().is_empty());
        assert_eq!(sidebar.get_sidebar(), 1);
        assert!(dialog.get_dialog_open());

        button(&app, "Cancel").invoke_accessible_default_action();
        flush();
        assert!(!dialog.get_dialog_open());
        for control in [&play, &volume, &position, &video] {
            assert_eq!(control.accessible_enabled(), Some(true));
        }
    }

    play.invoke_accessible_default_action();
    volume.set_accessible_value("78");
    position.set_accessible_value("40");
    video.invoke_accessible_default_action();
    flush();
    assert_eq!(transport_calls.get(), 1);
    assert_eq!(*volume_changes.borrow(), [78.0]);
    assert_eq!(*seek_requests.borrow(), [0.4]);
    assert_eq!(sidebar.get_sidebar(), 6);
}

#[test]
fn external_track_alert_waits_for_the_picker_and_keeps_player_shortcuts_out() {
    let app = player(0);
    let dialog = app.global::<PlayerDialogState>();
    let invoked = Rc::new(RefCell::new(false));
    let transport = invoked.clone();
    app.global::<PlayerControlActions>()
        .on_dispatch_key_binding(move |text, control, alt, shift, meta, _| {
            if text == "p" && !control && !alt && !shift && !meta {
                *transport.borrow_mut() = true;
                return true;
            }
            false
        });

    dialog.set_dialog_open(true);
    dialog.invoke_report_track_error(TrackAttachmentError::Audio);
    flush();
    assert_eq!(dialog.get_track_error(), TrackAttachmentError::None);
    dialog.set_dialog_open(false);
    flush();
    assert_eq!(dialog.get_track_error(), TrackAttachmentError::Audio);
    assert!(dialog.get_dialog_open());
    key(&app, "p");
    assert!(!*invoked.borrow());
    key(&app, Key::Return);
    assert_eq!(dialog.get_track_error(), TrackAttachmentError::None);
    assert!(!dialog.get_dialog_open());

    dialog.invoke_report_track_error(TrackAttachmentError::Subtitle);
    flush();
    button(&app, "OK").invoke_accessible_default_action();
    flush();
    assert!(!dialog.get_dialog_open());

    dialog.set_dialog_open(true);
    dialog.invoke_report_track_error(TrackAttachmentError::Video);
    dialog.invoke_clear_track_errors();
    dialog.set_dialog_open(false);
    flush();
    assert_eq!(dialog.get_track_error(), TrackAttachmentError::None);
    key(&app, "p");
    assert!(*invoked.borrow());
}
