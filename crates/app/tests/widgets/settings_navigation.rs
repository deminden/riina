//! Exercise Settings and Welcome routes with headless window input.
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use riina_ui::{
    PluginPreferencesRow, PreferencesHelp, PreferencesHelpTopic, PreferencesWindow, UtilityAction,
    UtilitySettingsState, VideoSettingsState, WelcomeWindow,
};
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize, ModelRc, VecModel,
    platform::{Key, PointerEventButton, WindowEvent},
};
use std::{cell::Cell, error::Error, rc::Rc};

fn button(settings: &PreferencesWindow, label: &str) -> Result<ElementHandle, Box<dyn Error>> {
    let mut candidates = ElementHandle::find_by_accessible_label(settings, label)
        .filter(|element| element.accessible_role() == Some(AccessibleRole::Button));
    let button = candidates
        .next()
        .ok_or_else(|| format!("Missing Settings route {label}"))?;
    assert!(
        candidates.next().is_none(),
        "Multiple Settings routes for {label}"
    );
    Ok(button)
}

fn select(settings: &PreferencesWindow, label: &str) -> Result<(), Box<dyn Error>> {
    button(settings, label)?.invoke_accessible_default_action();
    super::flush();
    Ok(())
}

fn press_key(settings: &PreferencesWindow, key: impl Into<slint::SharedString>) {
    let text: slint::SharedString = key.into();
    settings
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    settings
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    super::flush();
}

#[test]
fn settings_category_arrows_skip_subsections_and_reveal_the_selection() -> Result<(), Box<dyn Error>>
{
    i_slint_backend_testing::init_no_event_loop();
    let settings = PreferencesWindow::new()?;
    slint::select_bundled_translation("en")?;
    settings.window().set_size(LogicalSize::new(600.0, 480.0));
    settings.show()?;
    super::flush();
    let general = button(&settings, "General")?;
    general.invoke_accessible_default_action();
    super::flush();

    let position = LogicalPosition::new(100.0, 220.0);
    settings
        .window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    settings
        .window()
        .dispatch_event(WindowEvent::PointerScrolled {
            position,
            delta_x: 0.0,
            delta_y: -480.0,
        });
    super::flush();
    // A clipped row is omitted from the visible accessibility query.
    assert!(general.absolute_position().y + general.size().height <= 52.0);

    for (index, category) in [
        "General",
        "Interface",
        "Video",
        "Audio",
        "Subtitles",
        "Network",
        "Control",
        "Key Bindings",
        "Advanced",
        "Plugins",
        "Utilities",
    ]
    .into_iter()
    .enumerate()
    .skip(1)
    {
        press_key(&settings, Key::DownArrow);
        let row = ElementHandle::find_by_accessible_label(&settings, category)
            .find(|row| row.accessible_item_index() == Some(index))
            .ok_or_else(|| format!("Missing visible Settings category {category}"))?;
        assert_eq!(row.accessible_checked(), Some(true), "{category}");
        let y = row.absolute_position().y;
        assert!(
            y >= 52.0 && y + row.size().height <= 480.0,
            "{category} {y}"
        );
    }
    press_key(&settings, Key::DownArrow);
    assert_eq!(settings.get_selected_pane(), 10);
    press_key(&settings, Key::UpArrow);
    assert_eq!(
        button(&settings, "Plugins")?.accessible_checked(),
        Some(true)
    );
    settings.hide()?;
    Ok(())
}

#[test]
fn control_sidebar_tracks_scrolling_and_reveals_both_sections() -> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let settings = PreferencesWindow::new()?;
    slint::select_bundled_translation("en")?;
    settings.window().set_size(LogicalSize::new(600.0, 480.0));
    settings.show()?;
    super::flush();

    select(&settings, "Control")?;
    assert_eq!(
        button(&settings, "Trackpad")?.accessible_checked(),
        Some(true)
    );
    settings.set_control_scroll_position(-64.0);
    super::flush();
    assert_eq!(button(&settings, "Mouse")?.accessible_checked(), Some(true));
    select(&settings, "Trackpad")?;
    assert_eq!(settings.get_control_scroll_position(), 0.0);
    select(&settings, "Mouse")?;
    assert_eq!(settings.get_control_scroll_position(), -158.0);
    settings.invoke_reveal_control_section(3);
    super::flush();
    assert_eq!(button(&settings, "Mouse")?.accessible_checked(), Some(true));
    assert_eq!(settings.get_control_scroll_position(), -246.0);

    settings.window().set_size(LogicalSize::new(750.0, 670.0));
    super::flush();
    select(&settings, "Mouse")?;
    assert_eq!(settings.get_control_scroll_position(), -56.0);
    assert_eq!(button(&settings, "Mouse")?.accessible_checked(), Some(true));
    select(&settings, "Trackpad")?;
    assert_eq!(
        button(&settings, "Trackpad")?.accessible_checked(),
        Some(true)
    );
    settings.hide()?;
    Ok(())
}

#[test]
fn interface_help_stays_anchored_and_dismisses_transiently() -> Result<(), Box<dyn Error>> {
    const LABEL: &str = "More interface settings";
    i_slint_backend_testing::init_no_event_loop();
    let settings = PreferencesWindow::new()?;
    settings.set_disable_animations(true);
    settings.window().set_size(LogicalSize::new(600.0, 480.0));
    settings.show()?;
    super::flush();

    select(&settings, "Interface")?;
    let info = button(&settings, LABEL)?;
    let before_scroll = info.absolute_position();
    settings.set_liquid_glass_expanded(true);
    select(&settings, "Accessibility")?;
    let scroll = settings.get_interface_scroll_position();
    assert_eq!(scroll, settings.get_interface_accessibility_target());
    assert_eq!(settings.get_selected_interface_section(), 6);
    assert_eq!(info.absolute_position(), before_scroll);
    let animations = button(&settings, "Help with Disable animations")?;
    let visible_y = animations.absolute_position().y;
    assert!(visible_y >= before_scroll.y + info.size().height);
    assert!(visible_y + animations.size().height <= 480.0);

    info.mock_single_click(PointerEventButton::Left);
    super::flush();
    assert_eq!(info.accessible_expanded(), Some(true));
    press_key(&settings, Key::Escape);
    assert_eq!(info.accessible_expanded(), Some(false));
    press_key(&settings, Key::Return);
    assert_eq!(info.accessible_expanded(), Some(true));
    assert_eq!(settings.get_interface_scroll_position(), scroll);

    select(&settings, "Audio")?;
    select(&settings, "Interface")?;
    assert_eq!(info.accessible_expanded(), Some(false));
    select(&settings, LABEL)?;
    assert_eq!(info.accessible_expanded(), Some(true));
    settings.invoke_dismiss_settings_overlays();
    assert_eq!(info.accessible_expanded(), Some(false));
    settings.hide()?;
    Ok(())
}

#[test]
fn settings_help_dispatches_the_visible_topic_without_changing_preferences()
-> Result<(), Box<dyn Error>> {
    use PreferencesHelpTopic::*;

    i_slint_backend_testing::init_no_event_loop();
    let settings = PreferencesWindow::new()?;
    slint::select_bundled_translation("en")?;
    settings.set_disable_animations(true);
    settings.window().set_size(LogicalSize::new(600.0, 4096.0));
    let requested = Rc::new(Cell::new((None, 0)));
    let record = requested.clone();
    settings.global::<PreferencesHelp>().on_open(move |topic| {
        record.set((Some(topic), record.get().1 + 1));
    });
    let changes = Rc::new(Cell::new(0));
    let record = changes.clone();
    settings.on_settings_changed(move || record.set(record.get() + 1));
    settings.show()?;

    for (page, subject, topic) in [
        (1, "Disable animations", Animations),
        (2, "Tone Mapping", ToneMapping),
        (2, "Target peak (nits)", TargetPeak),
        (2, "Tone mapping algorithm", ToneMappingAlgorithm),
        (2, "Tone-mapping parameter", ToneMappingParameter),
        (3, "Audio driver", AudioDriver),
        (3, "S/PDIF output", AudioPassthrough),
        (3, "ReplayGain", ReplayGain),
        (3, "Gapless playback", GaplessAudio),
        (4, "Override level", SubtitleOverrides),
        (4, "Border Style", SubtitleBorderStyle),
        (4, "OpenSubtitles API key", OpenSubtitles),
        (5, "Buffer before starting playback", CachePauseInitial),
        (5, "Seconds to buffer before restarting", CachePauseWait),
        (5, "Seconds to prefetch", CachePrefetch),
        (5, "Cache buffer size (KiB)", CacheSize),
        (5, "Enable mpv's youtube-dl script", OnlineVideos),
        (7, "Key Bindings", KeyBindings),
        (8, "Enable advanced settings", MpvOptions),
    ] {
        settings.set_selected_pane(page);
        super::flush();
        let count = requested.get().1;
        select(&settings, &format!("Help with {subject}"))?;
        assert_eq!(requested.get(), (Some(topic), count + 1));
    }

    settings.set_selected_pane(4);
    settings
        .subtitle_settings()
        .set_open_subtitles_provider_index(1);
    super::flush();
    select(&settings, "Get an Assrt API token")?;
    assert_eq!(requested.get(), (Some(Assrt), 20));
    assert!(
        ElementHandle::find_by_accessible_label(&settings, "Help with OpenSubtitles API key")
            .next()
            .is_none()
    );

    settings.set_selected_pane(7);
    settings.window().set_size(LogicalSize::new(600.0, 620.0));
    super::flush();
    button(&settings, "Help with Key Bindings")?.mock_single_click(PointerEventButton::Left);
    assert_eq!(requested.get(), (Some(KeyBindings), 21));
    settings
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: " ".into() });
    settings
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: " ".into() });
    assert_eq!(requested.get(), (Some(KeyBindings), 22));
    assert_eq!(changes.get(), 0);
    settings.hide()?;
    Ok(())
}

#[test]
fn utility_actions_dispatch_once_after_confirmation() -> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let settings = PreferencesWindow::new()?;
    settings.set_disable_animations(true);
    settings.window().set_size(LogicalSize::new(750.0, 670.0));
    let received = Rc::new(Cell::new((UtilityAction::None, 0)));
    let recorded = received.clone();
    settings.on_utility_confirmed(move |action| {
        recorded.set((action, recorded.get().1 + 1));
        if action == UtilityAction::ClearThumbnails {
            "".into()
        } else {
            "Done.".into()
        }
    });
    settings.show()?;
    super::flush();
    select(&settings, "Utilities")?;

    let key = |key| press_key(&settings, key);

    select(&settings, "Clear Saved Playback Progress")?;
    let general = button(&settings, "General")?;
    assert_eq!(general.accessible_enabled(), Some(false));
    general.invoke_accessible_default_action();
    assert_eq!(settings.get_selected_pane(), 10);
    key(Key::Escape);
    assert_eq!(received.get(), (UtilityAction::None, 0));
    select(&settings, "Clear Playback History")?;
    key(Key::Return);
    assert_eq!(received.get(), (UtilityAction::None, 0));

    for (index, (label, action)) in [
        ("Restore Suppressed Alerts", UtilityAction::RestoreAlerts),
        (
            "Clear Saved Playback Progress",
            UtilityAction::ClearProgress,
        ),
        ("Clear Playback History", UtilityAction::ClearHistory),
        ("Clear Thumbnail Cache", UtilityAction::ClearThumbnails),
    ]
    .into_iter()
    .enumerate()
    {
        select(&settings, label)?;
        assert_eq!(received.get().1, index);
        key(Key::Tab);
        key(Key::Return);
        assert_eq!(received.get(), (action, index + 1));
        if action != UtilityAction::ClearThumbnails {
            key(Key::Return);
            assert_eq!(received.get(), (action, index + 1));
        }
    }
    select(&settings, "Clear Playback History")?;
    settings.invoke_dismiss_settings_overlays();
    key(Key::Tab);
    key(Key::Return);
    assert_eq!(received.get().1, 4);
    settings.hide()?;
    Ok(())
}

#[test]
fn default_application_sheet_keeps_input_and_restores_focus() -> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let settings = PreferencesWindow::new()?;
    slint::select_bundled_translation("en")?;
    settings.window().set_size(LogicalSize::new(750.0, 670.0));
    let owner = settings.as_weak();
    settings.on_utilities_open_default_apps(move || {
        if let Some(window) = owner.upgrade() {
            window
                .global::<UtilitySettingsState>()
                .set_utilities_default_app_sheet_open(true);
        }
    });
    let requests = Rc::new(Cell::new((0, (false, false, false))));
    let recorded = requests.clone();
    settings.on_utilities_default_apps_requested(move |video, audio, playlist| {
        recorded.set((recorded.get().0 + 1, (video, audio, playlist)));
    });
    settings.show()?;
    super::flush();
    select(&settings, "Utilities")?;
    let state = settings.global::<UtilitySettingsState>();
    let open = || state.get_utilities_default_app_sheet_open();
    let key = |key| press_key(&settings, key);

    select(&settings, "Set Riina as the Default Application")?;
    let general = button(&settings, "General")?;
    general.mock_single_click(PointerEventButton::Left);
    assert_eq!(general.accessible_enabled(), Some(false));
    general.invoke_accessible_default_action();
    let search = ElementHandle::find_by_accessible_label(&settings, "Search Settings")
        .next()
        .ok_or("Missing Settings search field behind confirmation")?;
    assert_eq!(search.accessible_enabled(), Some(false));
    search.set_accessible_value("Resume");
    let clear_history = button(&settings, "Clear Playback History")?;
    assert_eq!(clear_history.accessible_enabled(), Some(false));
    clear_history.invoke_accessible_default_action();
    super::flush();
    assert_eq!(settings.get_selected_pane(), 10);
    assert!(settings.get_search_query().is_empty());
    assert!(open());
    key(Key::Escape);
    assert!(!open());
    assert_eq!(requests.get().0, 0);

    key(Key::Return);
    assert!(open());
    key(Key::Tab);
    press_key(&settings, " ");
    assert!(!state.get_utilities_default_video());
    key(Key::Backtab);
    key(Key::Tab);
    press_key(&settings, " ");
    assert!(state.get_utilities_default_video());
    for _ in 0..2 {
        key(Key::Tab);
        press_key(&settings, " ");
    }
    let enter: slint::SharedString = Key::Return.into();
    settings.window().dispatch_event(WindowEvent::KeyPressed {
        text: enter.clone(),
    });
    super::flush();
    assert!(!open());
    assert_eq!(requests.get(), (1, (true, false, false)));
    settings
        .window()
        .dispatch_event(WindowEvent::KeyPressRepeated {
            text: enter.clone(),
        });
    super::flush();
    assert!(!open());
    assert_eq!(requests.get().0, 1);
    settings
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: enter });
    settings.hide()?;
    Ok(())
}

#[test]
fn settings_switch_and_disclosure_activate_on_first_click() -> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let settings = PreferencesWindow::new()?;
    settings.set_disable_animations(true);
    settings.window().set_size(LogicalSize::new(750.0, 670.0));
    let general = settings.general_settings();
    general.set_allow_multiple_windows(true);
    settings.show()?;
    super::flush();

    assert!(!general.get_group_simultaneous_opens_in_playlist());
    ElementHandle::find_by_accessible_label(
        &settings,
        "Group media in playlist when opening multiple files at once",
    )
    .find(|element| element.accessible_role() == Some(AccessibleRole::Switch))
    .ok_or("Missing media grouping switch")?
    .mock_single_click(PointerEventButton::Left);
    assert!(general.get_group_simultaneous_opens_in_playlist());

    settings
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: " ".into() });
    settings
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: " ".into() });
    assert!(!general.get_group_simultaneous_opens_in_playlist());

    assert!(!general.get_when_media_opened_expanded());
    button(&settings, "When media is opened")?.mock_single_click(PointerEventButton::Left);
    assert!(general.get_when_media_opened_expanded());
    settings.hide()?;
    Ok(())
}

#[test]
fn welcome_actions_accept_first_pointer_clicks() -> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let welcome = WelcomeWindow::new()?;
    slint::select_bundled_translation("en")?;
    let file_requests = Rc::new(Cell::new(0));
    let recorded = file_requests.clone();
    welcome.on_open_file(move || recorded.set(recorded.get() + 1));
    let url_requests = Rc::new(Cell::new(0));
    let recorded = url_requests.clone();
    welcome.on_open_url(move || recorded.set(recorded.get() + 1));
    welcome.show()?;
    super::flush();

    ElementHandle::find_by_accessible_label(&welcome, "Open a media file")
        .next()
        .ok_or("Missing Welcome file action")?
        .mock_single_click(PointerEventButton::Left);
    assert_eq!(file_requests.get(), 1);
    ElementHandle::find_by_accessible_label(&welcome, "Open media from a URL")
        .next()
        .ok_or("Missing Welcome URL action")?
        .mock_single_click(PointerEventButton::Left);
    assert_eq!(url_requests.get(), 1);
    welcome.hide()?;
    Ok(())
}

#[test]
fn settings_pointer_clicks_select_sections_and_open_the_requested_plugin_row()
-> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let settings = PreferencesWindow::new()?;
    settings.set_disable_animations(true);
    settings.window().set_size(LogicalSize::new(750.0, 670.0));
    settings.set_plugin_rows(ModelRc::new(VecModel::from(vec![
        PluginPreferencesRow {
            name: "No form".into(),
            ..Default::default()
        },
        PluginPreferencesRow {
            name: "Form".into(),
            has_settings: true,
            ..Default::default()
        },
    ])));
    let requested = Rc::new(Cell::new(None));
    let selection = requested.clone();
    settings.on_plugin_row_settings(move |index| selection.set(Some(index)));
    settings.show()?;
    super::flush();

    button(&settings, "History")?.mock_single_click(PointerEventButton::Left);
    assert_eq!(settings.get_selected_general_section(), 1);
    button(&settings, "Plugins")?.mock_single_click(PointerEventButton::Left);
    assert_eq!(settings.get_selected_pane(), 9);
    assert!(
        ElementHandle::find_by_accessible_label(&settings, "Settings for No form")
            .next()
            .is_none()
    );
    button(&settings, "Settings for Form")?.mock_single_click(PointerEventButton::Left);
    assert_eq!(requested.get(), Some(1));
    settings.hide()?;
    Ok(())
}

#[test]
fn navigation_selects_and_reveals_settings_sections() -> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let settings = PreferencesWindow::new()?;
    settings.set_disable_animations(true);
    settings.window().set_size(LogicalSize::new(750.0, 670.0));
    settings.show()?;
    super::flush();

    assert_eq!(settings.get_selected_pane(), 0);
    select(&settings, "History")?;
    assert_eq!(settings.get_selected_general_section(), 1);
    assert!(settings.get_general_scroll_position() < 0.0);

    select(&settings, "Interface")?;
    assert_eq!(settings.get_selected_pane(), 1);
    select(&settings, "Picture-in-Picture")?;
    assert_eq!(settings.get_selected_interface_section(), 5);
    assert!(settings.get_interface_scroll_position() < 0.0);

    select(&settings, "Audio")?;
    assert_eq!(settings.get_selected_pane(), 3);
    select(&settings, "Volume")?;
    assert_eq!(settings.get_selected_audio_section(), 1);
    assert!(settings.get_audio_scroll_position() < 0.0);

    select(&settings, "Subtitles")?;
    assert_eq!(settings.get_selected_pane(), 4);
    select(&settings, "Position")?;
    assert_eq!(settings.get_selected_subtitle_section(), 3);
    assert!(settings.get_subtitle_scroll_position() < 0.0);

    settings.hide()?;
    Ok(())
}

#[test]
fn video_form_changes_are_scoped_to_one_settings_window() -> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let first = PreferencesWindow::new()?;
    let second = PreferencesWindow::new()?;

    let first_video = first.global::<VideoSettingsState>();
    first_video.set_tone_mapping_enabled(false);
    first_video.set_video_scroll_position(-100.0);

    let second_video = second.global::<VideoSettingsState>();
    assert!(!first_video.get_tone_mapping_enabled());
    assert!(second_video.get_tone_mapping_enabled());
    assert_eq!(second_video.get_video_scroll_position(), 0.0);
    Ok(())
}

#[test]
fn interface_scroll_wheel_switches_edit_the_saved_control_settings() -> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let settings = PreferencesWindow::new()?;
    settings.set_disable_animations(true);
    // Tall enough for the Interface page to build its controller card.
    settings.window().set_size(LogicalSize::new(750.0, 2000.0));
    let controls = settings.global::<riina_ui::ControlSettingsState>();
    controls.set_control_disable_play_slider_scrolling(true);
    controls.set_control_disable_volume_slider_scrolling(false);
    settings.show()?;
    super::flush();
    select(&settings, "Interface")?;
    let switch = |label: &str| {
        ElementHandle::find_by_accessible_label(&settings, label)
            .find(|element| element.accessible_checkable() == Some(true))
            .ok_or_else(|| format!("Missing Interface switch {label}"))
    };
    let playback = switch("Prevent scroll wheel from changing playback position")?;
    let volume = switch("Prevent scroll wheel from changing volume")?;
    assert_eq!(playback.accessible_checked(), Some(true));
    assert_eq!(volume.accessible_checked(), Some(false));
    playback.invoke_accessible_default_action();
    volume.invoke_accessible_default_action();
    super::flush();
    assert!(!controls.get_control_disable_play_slider_scrolling());
    assert!(controls.get_control_disable_volume_slider_scrolling());
    settings.hide()?;
    Ok(())
}
