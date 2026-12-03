//! Real player widgets on Slint's headless backend; native focus is checked separately.
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use riina_app::automatic_music_mode;
use riina_ui::*;
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize,
    platform::{Key, PointerEventButton, WindowEvent},
};
use std::{cell::RefCell, rc::Rc};

#[path = "quick_settings/navigation.rs"]
mod navigation;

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

#[path = "widgets/player_dialogs.rs"]
mod player_dialogs;

#[path = "widgets/player_menu.rs"]
mod player_menu;

#[path = "widgets/plugin_menus.rs"]
mod plugin_menus;

#[path = "widgets/playlist_actions.rs"]
mod playlist_actions;

#[path = "widgets/playlist_ime.rs"]
mod playlist_ime;

#[path = "widgets/playlist_drag.rs"]
mod playlist_drag;

#[path = "widgets/controller_geometry.rs"]
mod controller_geometry;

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

#[expect(
    clippy::unwrap_used,
    reason = "The Quick Settings scroll viewport is part of the widget under test"
)]
fn assert_control_in_settings_viewport(app: &PlayerWindow, control: &ElementHandle) {
    let viewport = ElementHandle::find_by_element_id(app, "PlayerWindow::scroll-page")
        .next()
        .unwrap();
    let origin = viewport.absolute_position();
    let viewport_size = viewport.size();
    let position = control.absolute_position();
    let size = control.size();
    assert!(
        size.width > 0.0
            && size.height > 0.0
            && position.x >= origin.x - 0.1
            && position.y >= origin.y - 0.1
            && position.x + size.width <= origin.x + viewport_size.width + 0.1
            && position.y + size.height <= origin.y + viewport_size.height + 0.1,
        "Control {position:?} {size:?} is clipped by viewport {origin:?} {viewport_size:?}"
    );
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
fn speed_draft_survives_observations_and_a_shorter_viewport() {
    let app = player(6);
    let submissions = Rc::new(RefCell::new(Vec::new()));
    let recorded = submissions.clone();
    app.global::<PlayerSidebarActions>()
        .on_set_speed_text(move |value| {
            recorded.borrow_mut().push(value.clone());
            QuickSettingsEdit {
                accepted: true,
                display_text: value,
            }
        });
    i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
    flush();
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

    focus(&app, &input);
    input.set_accessible_value("1.5");
    let short_height = 240.0;
    assert!(input.absolute_position().y > short_height);
    app.window().set_size(LogicalSize::new(720.0, short_height));
    flush();
    assert_control_in_settings_viewport(&app, &input);
    assert_eq!(input.accessible_value().as_deref(), Some("1.5"));
    assert!(submissions.borrow().is_empty());
    key(&app, Key::Return);
    assert_eq!(&*submissions.borrow(), &[slint::SharedString::from("1.5")]);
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
