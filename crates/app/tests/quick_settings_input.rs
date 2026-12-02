//! Real player widgets on Slint's headless backend; native focus is checked separately.
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use riina_app::automatic_music_mode;
use riina_ui::*;
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize,
    platform::{Key, PointerEventButton, WindowEvent},
};
use std::{cell::RefCell, rc::Rc};

#[path = "quick_settings/track_navigation.rs"]
mod track_navigation;

#[path = "quick_settings/equalizer.rs"]
mod equalizer;

#[path = "quick_settings/timing.rs"]
mod timing;

#[path = "quick_settings/presets.rs"]
mod presets;

#[path = "quick_settings/subtitle_colors.rs"]
mod subtitle_colors;

#[path = "quick_settings/workflows.rs"]
mod workflows;

#[path = "widgets/settings_navigation.rs"]
mod settings_navigation;

#[path = "widgets/localization.rs"]
mod localization;

#[path = "widgets/history_context.rs"]
mod history_context;

#[path = "widgets/plugin_menus.rs"]
mod plugin_menus;

#[path = "widgets/playlist_actions.rs"]
mod playlist_actions;

#[path = "widgets/playlist_drag.rs"]
mod playlist_drag;

#[path = "widgets/timeline.rs"]
mod timeline;

#[path = "widgets/timeline_preview.rs"]
mod timeline_preview;

#[path = "quick_settings/slider_replies.rs"]
mod slider_replies;

fn flush() {
    slint::platform::update_timers_and_animations();
}

#[test]
fn activation_click_query_uses_the_visible_video_area() {
    let app = player(0);
    app.window().set_size(LogicalSize::new(1120.0, 720.0));
    app.global::<PlayerAppearance>().set_platform_macos(true);
    app.set_show_player_title_row(true);
    app.global::<PlayerLayoutState>().set_osc_position(2);
    let controls = app.global::<PlayerControlsState>();
    controls.set_controls_visible(true);
    let update_scene = || {
        // The headless backend has no paint pass to instantiate conditional overlays.
        let probes = ElementHandle::find_by_element_id(&app, "PlayerInputBoundsProbe::root");
        assert!(probes.count() > 0);
        flush();
    };
    update_scene();

    let hits_video = |x, y| app.invoke_is_video_first_click_target(x, y);
    assert!(hits_video(560.0, 350.0));
    assert!(!hits_video(560.0, 10.0), "the title bar owns this point");
    assert!(!hits_video(560.0, 695.0), "the controller owns this point");
    assert!(!hits_video(-1.0, 350.0));

    controls.set_controls_visible(false);
    assert!(hits_video(560.0, 695.0));
    app.global::<PlayerLayoutState>()
        .set_always_show_on_top_icon(true);
    update_scene();
    assert!(
        !hits_video(1098.0, 12.0),
        "the floating pin owns this point"
    );
    let sidebars = app.global::<PlayerSidebarState>();
    sidebars.set_leading_sidebar(4);
    update_scene();
    assert!(!hits_video(40.0, 350.0), "the sidebar owns this point");
    assert!(hits_video(560.0, 350.0));
    app.global::<PlayerDialogState>().set_dialog_open(true);
    assert!(!hits_video(560.0, 350.0));
    app.global::<PlayerDialogState>().set_dialog_open(false);
    sidebars.set_leading_sidebar(0);

    let music = app.global::<PlayerMusicModeState>();
    music.set_music_mode(true);
    music.set_music_mode_live_catalog_height(160.0);
    music.set_music_mode_show_album_art(true);
    update_scene();
    assert!(hits_video(560.0, 200.0));
    assert!(!hits_video(15.0, 15.0), "Music Mode actions own this point");
    assert!(!hits_video(560.0, 650.0));
    music.set_music_mode_show_album_art(false);
    assert!(!hits_video(560.0, 200.0));
}

#[test]
fn playback_feedback_fits_long_detail_without_shrinking_the_card() {
    let app = player(0);
    let window = app.window();
    window.set_size(LogicalSize::new(420.0, 300.0));
    app.global::<CaptionText>().on_fit(|caption, _, _, _| {
        if caption.len() > 80 {
            "Beginning…End".into()
        } else {
            caption
        }
    });
    let feedback = app.global::<PlayerOsdState>();
    feedback.set_video_osd_visible(true);
    feedback.set_video_osd_text("Chapter 2".into());
    feedback.set_video_osd_detail("Long diagnostic text ".repeat(12).into());

    let card = ElementHandle::find_by_element_id(&app, "PlaybackOsd::root")
        .next()
        .expect("Loaded player must show a feedback card");
    let full_width = card.size().width;
    assert!((card.absolute_position().x + full_width - 420.0).abs() <= 1.0);

    feedback.set_video_osd_detail("Short detail".into());
    assert!(card.size().width < full_width);
}

#[test]
fn sidebar_and_controller_open_the_subtitle_chooser_without_cycling_tracks() {
    let app = player(2);
    let menus = Rc::new(RefCell::new(Vec::new()));
    let reported = menus.clone();
    app.global::<PlayerMenuActions>()
        .on_show_subtitle_menu(move |source, x, y| {
            assert!(x > 0.0 && y > 0.0);
            reported.borrow_mut().push(source);
        });
    focus(&app, &field(&app, "Choose nearby subtitle"));
    key(&app, Key::Return);
    assert_eq!(menus.take(), [SubtitleMenuSource::Sidebar; 2]);

    let controls = app.global::<PlayerControlsState>();
    controls.set_toolbar_visible_order(slint::ModelRc::new(slint::VecModel::from(vec![5])));
    controls.set_controls_visible(true);
    flush();
    focus(&app, &field(&app, "Switch Subtitle Track"));
    assert_eq!(menus.take(), [SubtitleMenuSource::Controller]);
}

#[expect(
    clippy::unwrap_used,
    reason = "Widget tests require a working headless player"
)]
fn player(pane: i32) -> PlayerWindow {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new().unwrap();
    bind_track_list_lookup(&app);
    bind_playlist_viewports(&app);
    app.global::<riina_ui::PlayerPreferences>()
        .set_disable_animations(true);
    app.set_loaded(true);
    app.global::<riina_ui::PlayerSidebarState>()
        .set_sidebar(pane);
    app.global::<riina_ui::PlaybackAudioState>()
        .set_audio_delay_text("0".into());
    app.global::<riina_ui::PlaybackSubtitleState>()
        .set_subtitle_delay_text("0".into());
    app.global::<riina_ui::PlaybackTimelineState>()
        .set_speed_edit_value("1".into());
    app.window().set_size(LogicalSize::new(1000.0, 900.0));
    app.show().unwrap();
    flush();
    app
}

#[expect(
    clippy::expect_used,
    reason = "A missing accessible field must fail the widget test"
)]
fn field(app: &PlayerWindow, label: &str) -> ElementHandle {
    let mut found = ElementHandle::find_by_accessible_label(app, label);
    let field = found
        .next()
        .expect("Numeric field must exist in the player");
    assert!(found.next().is_none(), "Ambiguous field label");
    field
}

fn focus(app: &PlayerWindow, field: &ElementHandle) {
    let position = field.absolute_position();
    let size = field.size();
    assert!(size.width > 0.0 && size.height > 0.0);
    let position = LogicalPosition::new(
        position.x + size.width / 2.0,
        position.y + size.height / 2.0,
    );
    app.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    app.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
    flush();
}

fn key(app: &PlayerWindow, text: impl Into<slint::SharedString>) {
    let text = text.into();
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    flush();
}

fn move_caret_to_end(app: &PlayerWindow) {
    // macOS uses Command+Right for text; Slint represents Command as Control.
    // Keep End for list navigation and the other platforms' text editors.
    if cfg!(target_os = "macos") {
        app.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Control.into(),
        });
        key(app, Key::RightArrow);
        app.window().dispatch_event(WindowEvent::KeyReleased {
            text: Key::Control.into(),
        });
        flush();
    } else {
        key(app, Key::End);
    }
}

fn delay_submissions(app: &PlayerWindow) -> Rc<RefCell<Vec<(DelayLane, String)>>> {
    let submissions = Rc::new(RefCell::new(Vec::new()));
    let recorded = submissions.clone();
    app.global::<riina_ui::PlayerSidebarActions>()
        .on_set_delay_text(move |lane, text| {
            recorded.borrow_mut().push((lane, text.to_string()));
            riina_core::timing_controls::parse_delay_seconds(&text).map_or_else(
                |_| QuickSettingsEdit::default(),
                |delay| QuickSettingsEdit {
                    accepted: true,
                    display_text: delay.to_string().into(),
                },
            )
        });
    submissions
}

#[test]
fn playback_timeline_observations_belong_to_each_player() {
    let first = player(0);
    let second = PlayerWindow::new().unwrap();
    let first_timeline = first.global::<PlaybackTimelineState>();
    let second_timeline = second.global::<PlaybackTimelineState>();

    first_timeline.set_seekable(true);
    first_timeline.set_duration(72.0);
    first_timeline.set_position(18.0);
    first_timeline.set_position_label("0:18".into());

    assert!(first_timeline.get_seekable());
    assert_eq!(first_timeline.get_duration(), 72.0);
    assert_eq!(first_timeline.get_position(), 18.0);
    assert_eq!(first_timeline.get_position_label(), "0:18");
    assert!(!second_timeline.get_seekable());
    assert_eq!(second_timeline.get_duration(), 0.0);
    assert_eq!(second_timeline.get_position(), 0.0);
    assert_eq!(second_timeline.get_position_label(), "--:--");
}

#[test]
fn playback_audio_observations_belong_to_each_player() {
    let first = player(0);
    let second = PlayerWindow::new().unwrap();
    let first_audio = first.global::<PlaybackAudioState>();
    let second_audio = second.global::<PlaybackAudioState>();

    first_audio.set_volume(27.0);
    first_audio.set_muted(true);
    first_audio.set_has_active_audio_track(true);
    first_audio.set_audio_delay(1.25);
    first_audio.set_audio_delay_text("1.25".into());
    first_audio.set_audio_equalizer_profile_index(4);
    second_audio.set_volume(61.0);

    assert_eq!(first_audio.get_volume(), 27.0);
    assert!(first_audio.get_muted());
    assert!(first_audio.get_has_active_audio_track());
    assert_eq!(second_audio.get_volume(), 61.0);
    assert!(!second_audio.get_muted());
    assert!(!second_audio.get_has_active_audio_track());
    assert_eq!(first_audio.get_audio_delay(), 1.25);
    assert_eq!(first_audio.get_audio_delay_text(), "1.25");
    assert_eq!(first_audio.get_audio_equalizer_profile_index(), 4);
    assert_eq!(second_audio.get_audio_delay(), 0.0);
    assert_eq!(second_audio.get_audio_delay_text(), "0");
    assert_eq!(second_audio.get_audio_equalizer_profile_index(), 0);
}

#[test]
fn playback_feedback_belongs_to_each_player() {
    let first = player(0);
    let second = PlayerWindow::new().unwrap();
    let first_feedback = first.global::<PlayerOsdState>();
    let second_feedback = second.global::<PlayerOsdState>();

    first_feedback.set_video_osd_visible(true);
    first_feedback.set_video_osd_text("Paused".into());
    first_feedback.set_screenshot_preview_visible(true);
    first_feedback.set_fullscreen_info_time("07:00".into());

    assert!(first_feedback.get_video_osd_visible());
    assert_eq!(first_feedback.get_video_osd_text(), "Paused");
    assert!(first_feedback.get_screenshot_preview_visible());
    assert_eq!(first_feedback.get_fullscreen_info_time(), "07:00");
    assert!(!second_feedback.get_video_osd_visible());
    assert!(second_feedback.get_video_osd_text().is_empty());
    assert!(!second_feedback.get_screenshot_preview_visible());
    assert!(second_feedback.get_fullscreen_info_time().is_empty());
}

#[test]
fn title_bar_pin_projects_and_toggles_the_player_window_level() {
    let app = player(0);
    app.set_show_player_title_row(true);
    app.global::<riina_ui::PlayerLayoutState>()
        .set_always_show_on_top_icon(true);
    let toggles = Rc::new(RefCell::new(Vec::new()));
    let recorded = toggles.clone();
    let weak = app.as_weak();
    app.on_window_level_changed(move || {
        if let Some(app) = weak.upgrade() {
            recorded.borrow_mut().push(app.get_native_window_on_top());
        }
    });
    flush();

    focus(&app, &button(&app, "Float on top"));
    assert!(app.get_native_window_on_top());
    focus(&app, &button(&app, "Remove float on top"));
    assert!(!app.get_native_window_on_top());
    assert!(
        !app.global::<riina_ui::PlayerPreferences>()
            .get_always_float_on_top()
    );
    assert_eq!(*toggles.borrow(), [true, false]);
}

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
    app.global::<PlayerMenuActions>()
        .on_toggle_pause(move || *transport.borrow_mut() = true);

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

#[test]
fn controller_hide_keeps_delay_focus_and_return_submits_once() {
    let app = player(1);
    let submissions = delay_submissions(&app);
    let input = field(&app, "Audio delay in seconds");
    focus(&app, &input);
    input.set_accessible_value("0.7");
    move_caret_to_end(&app);
    app.global::<riina_ui::PlayerControlsState>()
        .set_controls_visible(false);
    flush();
    key(&app, "5");
    assert_eq!(input.accessible_value().unwrap(), "0.75");
    key(&app, Key::Return);
    assert_eq!(&*submissions.borrow(), &[(DelayLane::Audio, "0.75".into())]);
}

#[test]
fn draft_survives_observations_and_escape_restores_latest_without_submission() {
    let app = player(1);
    app.set_fullscreen(true);
    let fullscreen_toggles = Rc::new(std::cell::Cell::new(0));
    let toggles = fullscreen_toggles.clone();
    app.global::<PlayerMenuActions>()
        .on_toggle_fullscreen(move || toggles.set(toggles.get() + 1));
    let submissions = delay_submissions(&app);
    let input = field(&app, "Audio delay in seconds");
    focus(&app, &input);
    input.set_accessible_value("-0.");
    app.global::<riina_ui::PlaybackAudioState>()
        .set_audio_delay_text("2".into());
    flush();
    assert_eq!(input.accessible_value().unwrap(), "-0.");
    key(&app, Key::Escape);
    assert_eq!(input.accessible_value().unwrap(), "2");
    assert!(submissions.borrow().is_empty());
    assert_eq!(fullscreen_toggles.get(), 0);
    assert_eq!(
        app.global::<riina_ui::PlayerSidebarState>().get_sidebar(),
        1
    );
    key(&app, Key::Escape);
    assert_eq!(
        fullscreen_toggles.get(),
        1,
        "Editing must return focus to the player"
    );
}

#[test]
fn changing_subtitle_lane_discards_its_draft_before_secondary_submission() {
    let app = player(2);
    app.global::<riina_ui::PlaybackSubtitleState>()
        .set_secondary_subtitle_delay_known(true);
    app.global::<riina_ui::PlaybackSubtitleState>()
        .set_secondary_subtitle_delay_text("-0.75".into());
    let submissions = delay_submissions(&app);
    let primary = field(&app, "Subtitle delay in seconds");
    focus(&app, &primary);
    primary.set_accessible_value("1.5");
    app.global::<riina_ui::PlaybackSubtitleState>()
        .set_edit_secondary_subtitle(true);
    flush();
    let secondary = field(&app, "Secondary subtitle delay in seconds");
    assert_eq!(secondary.accessible_value().unwrap(), "-0.75");
    assert!(submissions.borrow().is_empty());
    focus(&app, &secondary);
    secondary.set_accessible_value("-0.25");
    key(&app, Key::Return);
    assert_eq!(
        &*submissions.borrow(),
        &[(DelayLane::SecondarySubtitle, "-0.25".into())]
    );
}

#[test]
fn empty_submit_resets_and_invalid_submit_remains_editable_until_cancelled() {
    let app = player(1);
    let submissions = delay_submissions(&app);
    let input = field(&app, "Audio delay in seconds");
    focus(&app, &input);
    input.set_accessible_value("0.0000");
    key(&app, Key::Return);
    assert_eq!(input.accessible_value().unwrap(), "0");
    focus(&app, &input);
    input.set_accessible_value("");
    key(&app, Key::Return);
    assert_eq!(input.accessible_value().unwrap(), "0");
    focus(&app, &input);
    input.set_accessible_value("bad");
    key(&app, Key::Return);
    assert_eq!(input.accessible_value().unwrap(), "bad");
    key(&app, Key::Escape);
    assert_eq!(input.accessible_value().unwrap(), "0");
    assert_eq!(
        &*submissions.borrow(),
        &[
            (DelayLane::Audio, "0.0000".into()),
            (DelayLane::Audio, "".into()),
            (DelayLane::Audio, "bad".into())
        ]
    );
}

#[test]
fn tab_commits_a_dirty_field_once() {
    let app = player(1);
    let submissions = delay_submissions(&app);
    let input = field(&app, "Audio delay in seconds");
    focus(&app, &input);
    input.set_accessible_value("-1.25");
    key(&app, Key::Tab);
    assert_eq!(
        &*submissions.borrow(),
        &[(DelayLane::Audio, "-1.25".into())]
    );
}

#[test]
fn speed_uses_the_same_draft_and_escape_lifecycle() {
    let app = player(6);
    let input = field(&app, "Custom playback speed");
    focus(&app, &input);
    input.set_accessible_value("1.");
    app.global::<riina_ui::PlaybackTimelineState>()
        .set_speed_edit_value("2".into());
    flush();
    assert_eq!(input.accessible_value().unwrap(), "1.");
    key(&app, Key::Escape);
    assert_eq!(input.accessible_value().unwrap(), "2");
    assert_eq!(
        app.global::<riina_ui::PlayerSidebarState>().get_sidebar(),
        6
    );
}

#[test]
fn disabling_a_field_discards_its_draft_and_blocks_accessible_edits() {
    let app = player(1);
    let submissions = delay_submissions(&app);
    let input = field(&app, "Audio delay in seconds");
    focus(&app, &input);
    input.set_accessible_value("3");
    app.set_loaded(false);
    flush();
    input.set_accessible_value("5");
    key(&app, Key::Return);
    assert_eq!(input.accessible_value().unwrap(), "0");
    assert!(submissions.borrow().is_empty());
}

#[expect(
    clippy::unwrap_used,
    reason = "The widget test retains the player through tab selection"
)]
fn connect_settings_tabs(app: &PlayerWindow) {
    let weak = app.as_weak();
    app.global::<riina_ui::PlayerSidebarActions>()
        .on_select_settings_pane(move |pane| {
            let app = weak.upgrade().unwrap();
            if app
                .global::<riina_ui::PlayerSidebarState>()
                .get_settings_at_leading()
            {
                app.global::<riina_ui::PlayerSidebarState>()
                    .set_leading_sidebar(pane);
            } else {
                app.global::<riina_ui::PlayerSidebarState>()
                    .set_sidebar(pane);
            }
        });
}

fn button(app: &PlayerWindow, label: &str) -> ElementHandle {
    element_with_role(app, label, AccessibleRole::Button)
}

fn tab(app: &PlayerWindow, label: &str) -> ElementHandle {
    element_with_role(app, label, AccessibleRole::Tab)
}

#[expect(
    clippy::panic,
    reason = "A missing control must fail the widget test with its label and role"
)]
fn element_with_role(app: &PlayerWindow, label: &str, role: AccessibleRole) -> ElementHandle {
    ElementHandle::find_by_accessible_label(app, label)
        .find(|element| element.accessible_role() == Some(role))
        .unwrap_or_else(|| panic!("Missing {role:?}: {label}"))
}

#[test]
fn category_arrows_home_end_keep_focus_and_do_not_reach_playback() {
    let app = player(1);
    connect_settings_tabs(&app);
    let playback_keys = Rc::new(std::cell::Cell::new(0));
    let received = playback_keys.clone();
    app.global::<riina_ui::PlayerControlActions>()
        .on_dispatch_key_binding(move |_, _, _, _, _, _| {
            received.set(received.get() + 1);
            false
        });
    tab(&app, "Video").invoke_accessible_default_action();
    flush();
    assert_eq!(app.global::<PlayerSidebarState>().get_sidebar(), 6);
    assert_eq!(tab(&app, "Video").accessible_item_selected(), Some(true));
    assert_eq!(tab(&app, "Audio").accessible_item_selected(), Some(false));
    key(&app, Key::RightArrow);
    assert_eq!(app.global::<PlayerSidebarState>().get_sidebar(), 1);
    for (pressed, pane, label) in [
        (Key::LeftArrow, 6, "Video"),
        (Key::LeftArrow, 5, "Layout"),
        (Key::LeftArrow, 5, "Layout"),
        (Key::End, 2, "Subtitles"),
        (Key::RightArrow, 2, "Subtitles"),
        (Key::Home, 5, "Layout"),
        (Key::RightArrow, 6, "Video"),
        (Key::RightArrow, 1, "Audio"),
    ] {
        key(&app, pressed);
        assert_eq!(
            app.global::<riina_ui::PlayerSidebarState>().get_sidebar(),
            pane
        );
        assert_eq!(tab(&app, label).accessible_item_selected(), Some(true));
    }
    key(&app, " ");
    assert_eq!(
        app.global::<riina_ui::PlayerSidebarState>().get_sidebar(),
        1
    );
    assert_eq!(playback_keys.get(), 0);
}

#[test]
fn tab_leaves_the_category_group_for_the_page_in_one_step() {
    let app = player(1);
    connect_settings_tabs(&app);
    let browsed = Rc::new(std::cell::Cell::new(0));
    let count = browsed.clone();
    app.global::<PlayerMenuActions>()
        .on_browse_files(move |pane| {
            assert_eq!(pane, 1);
            count.set(count.get() + 1);
        });
    focus(&app, &tab(&app, "Audio"));
    key(&app, Key::Tab);
    key(&app, Key::Return);
    assert_eq!(
        browsed.get(),
        1,
        "Inactive categories must not add Tab stops"
    );
}

#[test]
fn layout_theme_uses_one_keyboard_stop_and_owns_unmodified_navigation() {
    let app = player(5);
    let appearance = app.global::<riina_ui::PlayerAppearance>();
    appearance.set_appearance_mode(2);
    let mut shortcuts = vec![MenuShortcutRow::default(); 4];
    shortcuts[0].shortcut = slint::Keys::from_parts(["Space"]).unwrap();
    shortcuts[2].shortcut = slint::Keys::from_parts(["Control", "RightArrow"]).unwrap();
    shortcuts[3].shortcut = slint::Keys::from_parts(["LeftArrow"]).unwrap();
    app.set_menu_shortcuts(slint::ModelRc::new(slint::VecModel::from(shortcuts)));
    let menu_calls = Rc::new(RefCell::new(Vec::new()));
    let received = menu_calls.clone();
    app.global::<PlayerMenuActions>()
        .on_seek_relative(move |seconds| received.borrow_mut().push(seconds));
    let received = menu_calls.clone();
    app.global::<PlayerMenuActions>()
        .on_toggle_pause(move || received.borrow_mut().push(0.0));
    let playback_keys = Rc::new(std::cell::Cell::new(0));
    let received = playback_keys.clone();
    let profile = menu_calls.clone();
    app.global::<riina_ui::PlayerControlActions>()
        .on_dispatch_key_binding(move |text, control, _, _, _, _| {
            let right: slint::SharedString = Key::RightArrow.into();
            if control && text == right {
                profile.borrow_mut().push(5.0);
                return true;
            }
            received.set(received.get() + 1);
            false
        });
    focus(&app, &tab(&app, "Layout"));
    key(&app, Key::Tab);
    playback_keys.set(0);
    for (pressed, expected) in [
        (Key::LeftArrow, 1),
        (Key::Home, 0),
        (Key::RightArrow, 1),
        (Key::End, 2),
        (Key::RightArrow, 2),
        (Key::LeftArrow, 1),
    ] {
        key(&app, pressed);
        assert_eq!(appearance.get_appearance_mode(), expected);
    }
    assert_eq!(playback_keys.get(), 0);
    assert!(menu_calls.borrow().is_empty());
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    key(&app, Key::RightArrow);
    app.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    assert_eq!(&*menu_calls.borrow(), &[5.0]);
    let initial = appearance.get_liquid_glass_osd();
    key(&app, Key::Tab);
    key(&app, " ");
    assert_ne!(appearance.get_liquid_glass_osd(), initial);
    assert_eq!(appearance.get_appearance_mode(), 1);
    key(&app, Key::Backtab);
    playback_keys.set(0);
    key(&app, Key::Home);
    assert_eq!(appearance.get_appearance_mode(), 0);
    assert_eq!(playback_keys.get(), 0);
    assert_eq!(&*menu_calls.borrow(), &[5.0]);
    app.invoke_focus_player();
    key(&app, Key::LeftArrow);
    assert_eq!(&*menu_calls.borrow(), &[5.0, -5.0]);
}

#[test]
fn layout_tab_reveals_lower_switches_in_both_narrow_sidebar_positions() {
    let app = player(5);
    app.window().set_size(LogicalSize::new(285.0, 310.0));
    let sidebar = app.global::<riina_ui::PlayerSidebarState>();
    for leading in [false, true] {
        sidebar.set_settings_at_leading(leading);
        sidebar.set_sidebar(if leading { 0 } else { 5 });
        sidebar.set_leading_sidebar(if leading { 5 } else { 0 });
        flush();
        let viewport =
            ElementHandle::find_by_element_id(&app, "PlayerSidebarContent::layout-scroll")
                .next()
                .unwrap();
        assert!(
            ElementHandle::find_by_accessible_label(&app, "Plugins on leading side")
                .next()
                .is_none_or(|row| row.absolute_position().y > 310.0)
        );
        focus(&app, &tab(&app, "Layout"));
        // The leading header places its Close button after the categories.
        for _ in 0..(13 + usize::from(leading)) {
            key(&app, Key::Tab);
        }
        let lower = field(&app, "Plugins on leading side");
        let position = lower.absolute_position();
        let lower_size = lower.size();
        let top = viewport.absolute_position().y;
        let right = viewport.absolute_position().x + viewport.size().width;
        assert!(
            position.y >= top && position.y + lower_size.height <= 310.0,
            "Layout did not reveal the focused row at {position:?}"
        );
        assert!(
            position.x + lower_size.width <= right + 0.5,
            "The focused switch remained clipped at {position:?}"
        );
        let initial = sidebar.get_plugins_at_leading();
        key(&app, " ");
        assert_ne!(sidebar.get_plugins_at_leading(), initial);
    }
}

#[test]
fn narrow_category_buttons_remain_inside_both_sidebar_headers() {
    let app = player(1);
    connect_settings_tabs(&app);
    for leading in [false, true] {
        app.global::<riina_ui::PlayerSidebarState>()
            .set_settings_at_leading(leading);
        app.global::<riina_ui::PlayerSidebarState>()
            .set_sidebar(if leading { 0 } else { 1 });
        app.global::<riina_ui::PlayerSidebarState>()
            .set_leading_sidebar(if leading { 1 } else { 0 });
        for compact in [false, true] {
            app.global::<riina_ui::PlayerAppearance>()
                .set_compact_ui(compact);
            for width in [285.0, 320.0, 440.0, 960.0] {
                app.window().set_size(LogicalSize::new(width, 600.0));
                flush();
                let close = button(&app, "Close sidebar");
                let close_x = close.absolute_position().x;
                let close_right = close_x + close.size().width;
                for label in ["Layout", "Video", "Audio", "Subtitles"] {
                    let tab = tab(&app, label);
                    let pos = tab.absolute_position();
                    let size = tab.size();
                    assert!(size.width >= 28.0 && size.height >= 24.0);
                    assert!(
                        pos.x >= 0.0 && pos.x + size.width <= width + 0.5,
                        "{label} clipped at width {width}, leading={leading}, compact={compact}: {pos:?} {size:?}"
                    );
                    assert!(
                        pos.x + size.width <= close_x || pos.x >= close_right,
                        "Category overlaps close control"
                    );
                }
                focus(&app, &tab(&app, "Audio"));
                key(&app, Key::End);
                assert_eq!(
                    if leading {
                        app.global::<riina_ui::PlayerSidebarState>()
                            .get_leading_sidebar()
                    } else {
                        app.global::<riina_ui::PlayerSidebarState>().get_sidebar()
                    },
                    2
                );
                key(&app, Key::Home);
                key(&app, Key::RightArrow);
                key(&app, Key::RightArrow);
            }
        }
    }
}

#[test]
fn tab_enters_the_delay_editor_from_its_slider_without_an_invisible_stop() {
    let app = player(1);
    let input = field(&app, "Audio delay in seconds");
    focus(&app, &field(&app, "Audio delay"));
    key(&app, Key::Tab);
    input.set_accessible_value("0.7");
    move_caret_to_end(&app);
    key(&app, "5");
    assert_eq!(input.accessible_value().unwrap(), "0.75");
}

#[test]
fn reverse_tab_leaves_the_editor_for_its_slider_and_commits_once() {
    let app = player(1);
    let submissions = delay_submissions(&app);
    let slider_changes = Rc::new(RefCell::new(Vec::new()));
    let changes = slider_changes.clone();
    app.global::<riina_ui::PlayerSidebarActions>()
        .on_set_delay(move |lane, value| changes.borrow_mut().push((lane, value)));
    let input = field(&app, "Audio delay in seconds");
    focus(&app, &input);
    input.set_accessible_value("0.75");
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Shift.into(),
    });
    key(&app, Key::Tab);
    app.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Shift.into(),
    });
    key(&app, Key::RightArrow);
    assert_eq!(&*submissions.borrow(), &[(DelayLane::Audio, "0.75".into())]);
    let changes = slider_changes.borrow();
    assert_eq!(
        changes.len(),
        1,
        "Reverse Tab must focus the preceding slider"
    );
    assert_eq!(changes[0].0, DelayLane::Audio);
    assert!((changes[0].1 - 0.05).abs() < 0.0001);
}

#[cfg(target_os = "windows")]
#[path = "../src/platform/windows/menu_modifiers.rs"]
mod menu_modifiers;

#[cfg(target_os = "windows")]
#[test]
fn menu_return_clears_a_consumed_alt_release_before_category_navigation() {
    let app = player(1);
    connect_settings_tabs(&app);
    let modified_keys = Rc::new(RefCell::new(Vec::new()));
    let recorded = modified_keys.clone();
    app.global::<riina_ui::PlayerControlActions>()
        .on_dispatch_key_binding(move |text, control, alt, shift, meta, _| {
            recorded
                .borrow_mut()
                .push((text.to_string(), control, alt, shift, meta));
            true
        });
    focus(&app, &tab(&app, "Audio"));
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Alt.into(),
    });
    modified_keys.borrow_mut().clear();
    key(&app, Key::LeftArrow);
    assert_eq!(
        app.global::<riina_ui::PlayerSidebarState>().get_sidebar(),
        1,
        "First reproduce the stale Alt rejection"
    );
    assert!(modified_keys.borrow().last().unwrap().2);
    modified_keys.borrow_mut().clear();
    menu_modifiers::reconcile_alt(app.window(), false);
    assert!(!app.get_menu_alternates_visible());
    key(&app, Key::LeftArrow);
    assert_eq!(
        app.global::<riina_ui::PlayerSidebarState>().get_sidebar(),
        6
    );
    assert!(
        modified_keys.borrow().is_empty(),
        "Plain Left must stay in the category group"
    );
}

#[cfg(target_os = "windows")]
#[test]
fn menu_return_preserves_a_physically_held_alt_and_other_modifiers() {
    let app = player(1);
    app.invoke_focus_player();
    let modifiers = Rc::new(RefCell::new(Vec::new()));
    let recorded = modifiers.clone();
    app.global::<riina_ui::PlayerControlActions>()
        .on_dispatch_key_binding(move |text, control, alt, shift, meta, _| {
            if text == "x" {
                recorded.borrow_mut().push((control, alt, shift, meta));
            }
            true
        });
    for modifier in [Key::Control, Key::Shift, Key::Alt] {
        app.window().dispatch_event(WindowEvent::KeyPressed {
            text: modifier.into(),
        });
    }
    menu_modifiers::reconcile_alt(app.window(), true);
    key(&app, "x");
    assert_eq!(&*modifiers.borrow(), &[(true, true, true, false)]);
    assert!(app.get_menu_alternates_visible());
    menu_modifiers::reconcile_alt(app.window(), false);
    key(&app, "x");
    assert_eq!(
        &*modifiers.borrow(),
        &[(true, true, true, false), (true, false, true, false)]
    );
    assert!(!app.get_menu_alternates_visible());
}

#[cfg(target_os = "windows")]
#[test]
fn menu_return_keeps_the_active_editor_draft_and_submission_scope() {
    let app = player(1);
    let submissions = delay_submissions(&app);
    let input = field(&app, "Audio delay in seconds");
    focus(&app, &input);
    input.set_accessible_value("0.7");
    key(&app, Key::End);
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Alt.into(),
    });
    menu_modifiers::reconcile_alt(app.window(), false);
    key(&app, "5");
    assert_eq!(input.accessible_value().unwrap(), "0.75");
    key(&app, Key::Return);
    assert_eq!(&*submissions.borrow(), &[(DelayLane::Audio, "0.75".into())]);
}

#[test]
fn theme_segments_fit_their_rail_and_keep_selection_after_palette_changes() {
    let app = player(5);
    for compact in [false, true] {
        app.global::<riina_ui::PlayerAppearance>()
            .set_compact_ui(compact);
        for width in [320.0, 960.0] {
            app.window().set_size(LogicalSize::new(width, 900.0));
            for (mode, label) in [(0, "Dark"), (1, "Light"), (2, "Auto"), (0, "Dark")] {
                let segment = button(&app, label);
                // At narrow widths this row is horizontally scrollable; test
                // its selection independently of the clipped pointer viewport.
                if width < 400.0 {
                    segment.invoke_accessible_default_action();
                    flush();
                } else {
                    focus(&app, &segment);
                }
                assert_eq!(
                    app.global::<riina_ui::PlayerAppearance>()
                        .get_appearance_mode(),
                    mode
                );
                app.global::<riina_ui::PlayerAppearance>()
                    .set_dark_theme(mode != 1);
                flush();
                let top = button(&app, "Dark").absolute_position().y;
                for (index, name) in ["Dark", "Light", "Auto"].iter().enumerate() {
                    let item = button(&app, name);
                    assert!(
                        (item.size().height - 20.0).abs() < 0.5,
                        "{name} must fit inside its 24 point rail with two point insets: {:?}",
                        item.size()
                    );
                    assert!((item.absolute_position().y - top).abs() < 0.5);
                    assert_eq!(
                        item.accessible_item_selected(),
                        Some(index == mode as usize)
                    );
                }
            }
        }
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "The checked-in triangle must provide the geometry under test"
)]
fn play_triangle_center() -> f32 {
    let svg =
        roxmltree::Document::parse(include_str!("../../../assets/icons/osc-play.svg")).unwrap();
    let root = svg.root_element();
    let view_box = root.attribute("viewBox").unwrap();
    let view: Vec<f32> = view_box
        .split_ascii_whitespace()
        .map(|value| value.parse().unwrap())
        .collect();
    let [origin, _, width, _]: [f32; 4] = view.try_into().unwrap();
    assert!(width.is_finite() && width > 0.0);

    // The asset uses an absolute move, a relative vertical edge, an absolute
    // line to the tip and a close. A triangle's centroid averages its vertices.
    let path = root
        .children()
        .find(|node| node.tag_name().name() == "path")
        .unwrap()
        .attribute("d")
        .unwrap();
    let (base, rest) = path.strip_prefix('M').unwrap().split_once('v').unwrap();
    let (height, tip) = rest.split_once('L').unwrap();
    let x_coordinate = |point: &str| {
        let (x, y) = point.split_once(' ').unwrap();
        assert!(y.parse::<f32>().unwrap().is_finite());
        x.parse::<f32>().unwrap()
    };
    let base_x = x_coordinate(base);
    let tip_x = x_coordinate(tip.strip_suffix('z').unwrap());
    assert!(
        height
            .parse::<f32>()
            .is_ok_and(|height| height.is_finite() && height != 0.0)
    );
    assert!(base_x.is_finite() && tip_x.is_finite() && base_x != tip_x);
    ((base_x + base_x + tip_x) / 3.0 - origin) / width
}

#[test]
fn transport_center_is_independent_of_audio_and_toolbar_population() {
    let triangle_center = play_triangle_center();
    let app = player(0);
    app.set_paused(true);
    app.global::<riina_ui::PlayerControlsState>()
        .set_controls_visible(true);
    app.global::<riina_ui::PlayerLayoutState>()
        .set_osc_position(0);
    for order in [vec![], vec![0], vec![7, 2, 1, 0], vec![7, 2, 1, 0, 6]] {
        app.global::<riina_ui::PlayerControlsState>()
            .set_toolbar_visible_order(slint::ModelRc::new(slint::VecModel::from(order)));
        for has_audio in [false, true] {
            app.global::<riina_ui::PlaybackAudioState>()
                .set_has_active_audio_track(has_audio);
            for compact in [false, true] {
                app.global::<riina_ui::PlayerAppearance>()
                    .set_compact_ui(compact);
                for (leading, trailing) in [(0, 0), (5, 0), (0, 5)] {
                    app.global::<riina_ui::PlayerSidebarState>()
                        .set_leading_sidebar(leading);
                    app.global::<riina_ui::PlayerSidebarState>()
                        .set_sidebar(trailing);
                    flush();
                    let play = button(&app, "Play");
                    let play_glyph = descendant(&play, "Tool::glyph");
                    let center = play.absolute_position().x + play.size().width / 2.0;
                    let expected = if leading != 0 {
                        680.0
                    } else if trailing != 0 {
                        320.0
                    } else {
                        500.0
                    };
                    assert!(
                        (center - expected).abs() < 0.5,
                        "transport drift: {center} != {expected}; audio={has_audio}, compact={compact}"
                    );
                    let play_ink_centroid = play_glyph.absolute_position().x
                        + play_glyph.size().width * triangle_center;
                    assert!(
                        (play_ink_centroid - center).abs() < 0.5,
                        "The triangle's filled area must look centered, not only its SVG box"
                    );
                    app.set_paused(false);
                    flush();
                    let pause = button(&app, "Pause");
                    assert_eq!(pause.absolute_position(), play.absolute_position());
                    assert_eq!(pause.size(), play.size());
                    let pause_glyph = descendant(&pause, "Tool::glyph");
                    assert!(
                        (pause_glyph.absolute_position().x + pause_glyph.size().width / 2.0
                            - center)
                            .abs()
                            < 0.5
                    );
                    app.set_paused(true);
                }
            }
        }
    }
}

#[test]
fn music_mode_transport_has_its_own_center_and_disjoint_utility_buttons() {
    let app = player(0);
    app.global::<riina_ui::PlayerMusicModeState>()
        .set_music_mode(true);
    app.global::<riina_ui::PlayerControlsState>()
        .set_controls_visible(true);
    app.global::<riina_ui::PlayerMusicModeState>()
        .set_music_mode_show_album_art(true);
    app.window().set_size(LogicalSize::new(300.0, 390.0));
    for dark in [false, true] {
        app.global::<riina_ui::PlayerAppearance>()
            .set_dark_theme(dark);
        for paused in [true, false] {
            app.set_paused(paused);
            flush();
            let label = if paused { "Play" } else { "Pause" };
            let play = button(&app, label);
            let center = play.absolute_position().x + play.size().width / 2.0;
            assert!((center - 152.0).abs() < 0.5);
            assert!((play.size().width - 28.0).abs() < 0.5);
            let glyph = descendant(&play, "Tool::glyph");
            let ink_center = glyph.absolute_position().x
                + glyph.size().width * if paused { 9.166_667 / 24.0 } else { 0.5 };
            assert!((ink_center - center).abs() < 0.5);
            let mut previous_right = 0.0;
            for label in [
                "Volume",
                "Previous media",
                label,
                "Next media",
                "Show playlist",
                "Hide album art",
            ] {
                let control = button(&app, label);
                let position = control.absolute_position();
                let size = control.size();
                assert!(position.x >= previous_right && position.x + size.width <= 300.0);
                assert!(
                    (position.y + size.height / 2.0
                        - play.absolute_position().y
                        - play.size().height / 2.0)
                        .abs()
                        < 0.5
                );
                previous_right = position.x + size.width;
            }
        }
    }
}

#[test]
fn first_timeline_pointer_press_seeks_instead_of_only_focusing() {
    let app = player(0);
    app.global::<riina_ui::PlaybackTimelineState>()
        .set_duration(60.0);
    app.global::<riina_ui::PlaybackTimelineState>()
        .set_seekable(true);
    app.global::<riina_ui::PlayerControlsState>()
        .set_controls_visible(true);
    let seeks = Rc::new(RefCell::new(Vec::new()));
    let recorded = seeks.clone();
    app.global::<riina_ui::PlayerControlActions>()
        .on_seek_timeline(move |value| recorded.borrow_mut().push(value));
    flush();
    focus(&app, &field(&app, "Playback position"));
    assert_eq!(seeks.borrow().len(), 1);
    assert!((seeks.borrow()[0] - 0.5).abs() < 0.01);
}

#[test]
fn narrow_controller_keeps_actions_disjoint_and_centers_when_symmetric_space_fits() {
    let app = player(0);
    app.set_paused(true);
    app.global::<riina_ui::PlayerControlsState>()
        .set_controls_visible(true);
    for width in [200.0, 285.0, 340.0, 360.0, 380.0, 400.0, 440.0] {
        app.window().set_size(LogicalSize::new(width, 600.0));
        flush();
        let play = button(&app, "Play");
        let mut previous_right = play.absolute_position().x + play.size().width;
        for name in [
            "Show plugins panel",
            "Toggle Picture-in-Picture",
            "Playlist and chapters",
            "Quick Settings",
        ] {
            let action = button(&app, name);
            let pos = action.absolute_position();
            let size = action.size();
            assert!(
                pos.x >= previous_right && pos.x + size.width <= width + 0.5,
                "{name} clips or overlaps at {width}: {pos:?} {size:?}"
            );
            previous_right = pos.x + size.width;
        }
        if [285.0, 360.0, 380.0, 400.0, 440.0].contains(&width) {
            assert!(
                (play.absolute_position().x + play.size().width / 2.0 - width / 2.0).abs() < 0.5,
                "Play should remain centered at {width}"
            );
        }
    }
}

#[expect(
    clippy::panic,
    reason = "A missing child must fail the widget test with its ID"
)]
fn descendant(element: &ElementHandle, id: &str) -> ElementHandle {
    element
        .query_descendants()
        .match_id(id)
        .find_first()
        .unwrap_or_else(|| panic!("Missing descendant: {id}"))
}

#[test]
fn controller_layout_tiles_keep_centered_reference_frames_and_even_gaps() {
    let app = player(5);
    for compact in [false, true] {
        app.global::<riina_ui::PlayerAppearance>()
            .set_compact_ui(compact);
        for width in [285.0_f32, 320.0, 960.0] {
            app.window().set_size(LogicalSize::new(width, 900.0));
            for mode in [0, 1, 2] {
                app.global::<riina_ui::PlayerAppearance>()
                    .set_appearance_mode(mode);
                app.global::<riina_ui::PlayerAppearance>()
                    .set_dark_theme(mode != 1);
                flush();
                let mut previous_right: Option<f32> = None;
                let first = button(&app, "Floating").absolute_position();
                for name in ["Floating", "Top", "Bottom"] {
                    let tile = button(&app, name);
                    let position = tile.absolute_position();
                    let size = tile.size();
                    assert!(
                        (size.width - 66.0).abs() < 0.5,
                        "{name} frame at {width}, compact={compact}: {size:?}"
                    );
                    assert!((size.height - 74.0).abs() < 0.5);
                    assert!((position.y - first.y).abs() < 0.5);
                    if let Some(right) = previous_right {
                        assert!((position.x - right - 8.0).abs() < 0.5);
                    }
                    previous_right = Some(position.x + size.width);
                    let preview = descendant(&tile, "LayoutChoice::preview");
                    assert!(
                        (preview.absolute_position().x + preview.size().width / 2.0
                            - position.x
                            - size.width / 2.0)
                            .abs()
                            < 0.5
                    );
                }
                // The narrow pane scrolls a 300-point page; compare against its
                // content center, not the portion currently inside the viewport.
                let sidebar_width = 360.0_f32.min(width * 0.8);
                let expected =
                    width - sidebar_width + 10.0 + (sidebar_width - 20.0).max(300.0) / 2.0;
                assert!(((first.x + previous_right.unwrap()) / 2.0 - expected).abs() < 0.5);
            }
        }
    }
}

#[test]
fn layout_rows_align_symbols_switches_and_section_rules_with_their_captions() {
    let app = player(5);
    fn center_y(element: &ElementHandle) -> f32 {
        element.absolute_position().y + element.size().height / 2.0
    }
    for compact in [false, true] {
        app.global::<riina_ui::PlayerAppearance>()
            .set_compact_ui(compact);
        flush();
        for component in [
            "SidebarPositionToggle",
            "SidebarSideChoice",
            "SidebarSectionTitle",
        ] {
            let rows: Vec<_> = ElementHandle::find_by_element_type_name(&app, component).collect();
            assert!(!rows.is_empty(), "Missing Layout component: {component}");
            for row in rows {
                let caption = descendant(&row, &format!("{component}::caption"));
                let parts = if component == "SidebarSectionTitle" {
                    ["leading-rule", "trailing-rule"]
                } else {
                    ["symbol", "switch-track"]
                };
                for part in parts {
                    let item = descendant(&row, &format!("{component}::{part}"));
                    if component == "SidebarSectionTitle" {
                        assert!(item.size().width > 20.0, "Section rules must span the page");
                    }
                    assert!(
                        (center_y(&item) - center_y(&caption)).abs() < 0.5,
                        "{component} {part} is not aligned with its label"
                    );
                }
            }
        }
        let icon = ElementHandle::find_by_element_id(&app, "LayoutSidebarPage::theme-symbol")
            .next()
            .unwrap();
        let label = ElementHandle::find_by_element_id(&app, "LayoutSidebarPage::theme-caption")
            .next()
            .unwrap();
        assert!((center_y(&icon) - center_y(&label)).abs() < 0.5);
    }
}
