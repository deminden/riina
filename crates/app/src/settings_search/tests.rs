use super::*;
use i_slint_backend_testing::{AccessibleRole, ElementHandle, testing_backend::mock_elapsed_time};
use riina_ui::VideoSettingsState;
use slint::{
    LogicalSize, SharedString,
    platform::{Key, PointerEventButton, WindowEvent, update_timers_and_animations},
};
use std::{cell::Cell, rc::Rc};

fn press(window: &PreferencesWindow, text: SharedString) {
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    update_timers_and_animations();
}

#[test]
fn keyboard_scrolls_the_result_list_and_escape_dismisses_it()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    connect(&window);
    window.window().set_size(LogicalSize::new(600.0, 480.0));
    window.show()?;
    ElementHandle::find_by_accessible_label(&window, "Search Settings")
        .next()
        .ok_or("Missing search field")?
        .mock_single_click(PointerEventButton::Left);
    press(&window, "a".into());
    let results = window.get_search_results();
    let last = results.row_count() - 1;
    assert!(last > 20, "The search should require a scroll in the popup");
    let assert_row_visible = |row: &PreferencesSearchResult| {
        let label = format!("{} {} {}", row.page_name, row.section_name, row.title);
        let rendered = ElementHandle::find_by_accessible_label(&window, &label)
            .find(|row| row.accessible_role() == Some(AccessibleRole::Button))
            .ok_or("Missing rendered result")?;
        let top = rendered.absolute_position().y;
        let height = rendered.size().height;
        assert!((height - row.row_height).abs() < 0.1, "{label}");
        assert!(top >= 47.5 && top + height <= 448.5, "{label} at {top}");
        Ok::<(), Box<dyn std::error::Error>>(())
    };
    let mut checked_nested_row = false;
    for _ in 0..=last {
        press(&window, Key::DownArrow.into());
        if !checked_nested_row {
            let selected = usize::try_from(window.get_selected_search_index())?;
            let row = results
                .row_data(selected)
                .ok_or("Missing selected result")?;
            if !row.parent_name.is_empty() && row.row_top > 400.0 {
                assert_row_visible(&row)?;
                checked_nested_row = true;
            }
        }
    }
    assert!(
        checked_nested_row,
        "Expected a nested result beyond the first view"
    );
    assert_eq!(window.get_selected_search_index(), i32::try_from(last)?);
    let row = results.row_data(last).ok_or("Missing last result")?;
    assert_row_visible(&row)?;

    for _ in 0..=last {
        press(&window, Key::UpArrow.into());
    }
    assert_eq!(window.get_selected_search_index(), 1);
    press(&window, Key::Escape.into());
    assert!(window.get_search_query().is_empty());
    assert_eq!(window.get_search_results().row_count(), 0);
    assert_eq!(window.get_selected_pane(), 0);
    window.hide()?;
    Ok(())
}

#[test]
fn search_dismissal_keeps_the_query_and_reopens_from_the_field()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    connect(&window);
    window.window().set_size(LogicalSize::new(600.0, 480.0));
    window.show()?;
    let focus_search = || {
        let input = ElementHandle::find_by_accessible_label(&window, "Search Settings")
            .next()
            .ok_or("Missing search field")?;
        input.mock_single_click(PointerEventButton::Left);
        Ok::<(), Box<dyn std::error::Error>>(())
    };
    focus_search()?;
    window.set_search_query("http proxy".into());
    update_timers_and_animations();
    assert!(window.get_search_results_open());

    window.invoke_settings_pointer_pressed(50.0, 25.0);
    window.invoke_settings_pointer_pressed(70.0, 90.0);
    assert!(window.get_search_results_open());

    let activate_window = |active| {
        window.set_settings_window_active(active);
        window
            .window()
            .dispatch_event(WindowEvent::WindowActiveChanged(active));
        update_timers_and_animations();
    };
    activate_window(false);
    mock_elapsed_time(20);
    activate_window(true);
    mock_elapsed_time(60);
    assert!(window.get_search_results_open());

    let native_focus = Rc::new(Cell::new(true));
    let focus = native_focus.clone();
    window.on_settings_retains_native_focus(move || focus.get());
    activate_window(false);
    mock_elapsed_time(60);
    assert!(window.get_search_results_open());
    native_focus.set(false);
    mock_elapsed_time(60);
    assert!(!window.get_search_results_open());
    assert_eq!(window.get_search_query(), "http proxy");
    activate_window(true);
    focus_search()?;
    press(&window, Key::DownArrow.into());
    assert!(window.get_search_results_open());

    window.invoke_settings_pointer_pressed(370.0, 90.0);
    assert!(!window.get_search_results_open());
    assert_eq!(window.get_search_query(), "http proxy");
    assert_eq!(window.get_selected_search_index(), -1);
    press(&window, Key::Return.into());
    assert!(!window.get_search_results_open());
    assert_eq!(window.get_selected_pane(), 0);

    press(&window, Key::DownArrow.into());
    assert!(window.get_search_results_open());
    assert_eq!(window.get_selected_search_index(), 1);
    press(&window, Key::Tab.into());
    assert!(!window.get_search_results_open());
    assert_eq!(window.get_search_query(), "http proxy");

    focus_search()?;
    press(&window, Key::DownArrow.into());
    press(&window, Key::Return.into());
    assert_eq!(window.get_selected_pane(), 5);
    assert!(!window.get_search_results_open());
    assert_eq!(window.get_search_query(), "http proxy");

    window.invoke_dismiss_settings_overlays();
    update_timers_and_animations();
    assert!(window.get_search_query().is_empty());
    assert!(!window.get_search_results_open());
    window.hide()?;
    Ok(())
}

#[test]
fn clicking_results_previews_across_pages_and_double_click_confirms()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    connect(&window);
    window.window().set_size(LogicalSize::new(600.0, 480.0));
    window.show()?;
    window.set_search_query("threads".into());
    update_timers_and_animations();

    let click_result = |label: &str| {
        ElementHandle::find_by_accessible_label(&window, label)
            .find(|item| item.accessible_role() == Some(AccessibleRole::Button))
            .ok_or("Missing search result")?
            .mock_single_click(PointerEventButton::Left);
        update_timers_and_animations();
        Ok::<(), Box<dyn std::error::Error>>(())
    };
    let assert_preview = |page, title: &str| -> Result<(), Box<dyn std::error::Error>> {
        assert!(window.get_search_results_open());
        assert_eq!(window.get_selected_pane(), page);
        let selection = usize::try_from(window.get_selected_search_index())?;
        let row = window
            .get_search_results()
            .row_data(selection)
            .ok_or("Missing selected search result")?;
        assert_eq!(row.title, title);
        assert!(
            ElementHandle::find_by_element_id(&window, "SettingsSearchOutline::ring")
                .next()
                .is_some()
        );
        Ok(())
    };

    click_result("Video Decoding Number of threads")?;
    assert_preview(2, "Number of threads")?;
    let audio = "Audio Hardware Audio decoding threads";
    click_result(audio)?;
    assert_preview(3, "Audio decoding threads")?;
    click_result(audio)?;
    assert!(!window.get_search_results_open());
    assert_eq!(window.get_selected_pane(), 3);
    assert_eq!(window.get_selected_search_index(), -1);
    assert_eq!(window.get_search_query(), "threads");
    window.hide()?;
    Ok(())
}

#[test]
fn search_reveals_a_live_control_and_restarts_its_outline() -> Result<(), Box<dyn std::error::Error>>
{
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    window.window().set_size(LogicalSize::new(600.0, 480.0));
    window.show()?;
    connect(&window);
    let activate = |query: &str, page: i32| -> Result<(), Box<dyn std::error::Error>> {
        window.invoke_search_query_changed(query.into());
        let row = window
            .get_search_results()
            .iter()
            .find(|row| !row.is_header && row.page_index == page)
            .ok_or("Missing search result")?;
        window.invoke_search_result_activated(row.target);
        update_timers_and_animations();
        Ok(())
    };
    let ring = || {
        ElementHandle::find_by_element_id(&window, "SettingsSearchOutline::ring")
            .next()
            .ok_or("Missing Settings search outline")
    };

    window.set_selected_pane(3);
    activate("Show album artwork in Music Mode", 0)?;
    assert!(
        window
            .global::<GeneralSettingsState>()
            .get_when_media_opened_expanded()
    );
    mock_elapsed_time(4);
    let toggle =
        ElementHandle::find_by_accessible_label(&window, "Show album artwork in Music Mode")
            .find(|row| row.accessible_role() == Some(AccessibleRole::Switch))
            .ok_or("Missing artwork toggle")?;
    assert!((ring()?.absolute_position().y - toggle.absolute_position().y + 2.0).abs() < 0.1);
    assert!(ring()?.computed_opacity() > 0.99);

    mock_elapsed_time(600);
    activate("Show album artwork in Music Mode", 0)?;
    mock_elapsed_time(230);
    assert!(ring()?.computed_opacity() > 0.99);
    mock_elapsed_time(600);
    mock_elapsed_time(220);
    assert!(ring()?.computed_opacity() < 0.01);

    activate("yt-dlp raw options", 5)?;
    let outline = ring()?;
    window.set_network_scroll_position(0.0);
    assert!(outline.absolute_position().y > 480.0);
    mock_elapsed_time(4);
    assert!(window.get_network_scroll_position() < 0.0);
    assert!(outline.absolute_position().y > 0.0);
    assert!(outline.absolute_position().y + outline.size().height < 480.0);
    let raw_options = ElementHandle::find_by_accessible_label(&window, "Raw options")
        .find(|row| row.accessible_role() == Some(AccessibleRole::TextInput))
        .ok_or("Missing raw options input")?;
    assert!(outline.absolute_position().y < raw_options.absolute_position().y);
    assert!(
        outline.absolute_position().y + outline.size().height > raw_options.absolute_position().y
    );
    window.hide()?;
    Ok(())
}

#[test]
fn indexed_controls_have_one_visible_outline_in_a_short_settings_window()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    window.window().set_size(LogicalSize::new(600.0, 480.0));
    window.set_platform_macos(true);
    window.set_live_text_available(true);
    window.set_force_dedicated_gpu_available(true);
    window
        .global::<GeneralSettingsState>()
        .set_inactive_pause_available(true);
    window
        .global::<GeneralSettingsState>()
        .set_suspend_pause_available(true);
    window
        .global::<riina_ui::KeyBindingSettingsState>()
        .set_key_binding_rows(ModelRc::new(VecModel::from(
            vec![riina_ui::KeyBindingRow::default(); 20],
        )));
    let subtitles = window.global::<SubtitleSettingsState>();
    window.show()?;
    connect(&window);

    for (index, entry) in ENTRIES.iter().enumerate() {
        // The two credential fields occupy the same space for different providers.
        subtitles.set_open_subtitles_provider_index(i32::from(entry.title == "Assrt.net token"));
        let target = i32::try_from(index)?;
        window.invoke_search_query_changed(entry.title.into());
        assert!(
            window
                .get_search_results()
                .iter()
                .any(|row| row.target == target),
            "{} {}",
            entry.page,
            entry.title
        );
        window.invoke_search_result_activated(target);
        update_timers_and_animations();
        let outlines = || ElementHandle::find_by_element_id(&window, "SettingsSearchOutline::ring");
        // Traverse the item tree before advancing the deferred reveal timer.
        let _ = outlines().count();
        mock_elapsed_time(8);
        update_timers_and_animations();
        let mut visible = outlines();
        let message = || format!("{} / {} / {}", entry.page, entry.section, entry.title);
        let outline = visible.next().ok_or_else(message)?;
        assert!(
            visible.next().is_none(),
            "Multiple outlines for {}",
            message()
        );
        let y = outline.absolute_position().y;
        let height = outline.size().height;
        assert!(
            y >= -0.5 && y + height <= 480.5 && height > 4.0,
            "{} at {y} x {height}",
            message()
        );
    }
    window.hide()?;
    Ok(())
}

#[test]
fn audio_search_reveals_codecs_without_changing_their_settings()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    window.window().set_size(LogicalSize::new(600.0, 480.0));
    window.set_selected_pane(3);
    connect(&window);
    window.show()?;
    let audio = window.global::<crate::AudioSettingsState>();
    let changed = Rc::new(Cell::new(0));
    let observed = changed.clone();
    window.on_settings_changed(move || observed.set(observed.get() + 1));
    let find = |name| ElementHandle::find_by_accessible_label(&window, name).next();
    let driver = find("Audio driver").ok_or("Missing driver selector")?;
    let device = find("Preferred audio device").ok_or("Missing device selector")?;
    assert!(driver.absolute_position().y + driver.size().height < device.absolute_position().y);
    let search = |query: &str, title: &str| {
        window.invoke_search_query_changed(query.into());
        let row = window
            .get_search_results()
            .iter()
            .find(|row| row.title == title && !row.is_header)
            .ok_or("Missing Audio result")?;
        window.invoke_search_result_activated(row.target);
        update_timers_and_animations();
        let _ = ElementHandle::find_by_element_id(&window, "SettingsSearchOutline::ring").count();
        mock_elapsed_time(8);
        update_timers_and_animations();
        Ok::<(), Box<dyn std::error::Error>>(())
    };

    window.invoke_reveal_audio_section(1);
    let collapsed_volume = window.get_audio_scroll_position();
    search("receiver supports", "S/PDIF output")?;
    assert!(!audio.get_audio_spdif_expanded());
    assert!(find("DTS-HD").is_none());
    search("dts hd", "DTS-HD")?;
    assert!(audio.get_audio_spdif_expanded());
    assert!(!audio.get_audio_spdif_dts_hd());
    assert_eq!(changed.get(), 0);

    find("DTS-HD")
        .ok_or("Missing codec switch")?
        .invoke_accessible_default_action();
    assert!(audio.get_audio_spdif_dts_hd());
    assert_eq!(changed.get(), 1);
    window.invoke_reveal_audio_section(1);
    assert!(window.get_audio_scroll_position() < collapsed_volume - 100.0);
    window.invoke_reveal_audio_section(0);
    find("S/PDIF output")
        .ok_or("Missing codec disclosure")?
        .invoke_accessible_default_action();
    update_timers_and_animations();
    assert!(!audio.get_audio_spdif_expanded());
    assert!(find("DTS-HD").is_none());
    assert!(audio.get_audio_spdif_dts_hd());
    assert_eq!(changed.get(), 1);
    window.invoke_reveal_audio_section(1);
    assert!((window.get_audio_scroll_position() - collapsed_volume).abs() < 0.1);
    search("prevent clipping", "Allow gain to clip")?;
    let clipping = find("Allow gain to clip").ok_or("Missing ReplayGain clipping control")?;
    clipping.mock_single_click(PointerEventButton::Left);
    assert!(!audio.get_audio_replay_gain_clip());
    audio.set_audio_replay_gain_index(1);
    update_timers_and_animations();
    clipping.mock_single_click(PointerEventButton::Left);
    assert!(audio.get_audio_replay_gain_clip());
    audio.set_audio_replay_gain_index(0);
    update_timers_and_animations();
    clipping.mock_single_click(PointerEventButton::Left);
    assert!(audio.get_audio_replay_gain_clip());
    window.hide()?;
    Ok(())
}

#[test]
fn narrow_video_settings_navigate_and_keep_tone_mapping_details_visible()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    window.window().set_size(LogicalSize::new(600.0, 480.0));
    window.set_selected_pane(2);
    crate::preferences::preferences_window::profile_window::connect_video_controls(&window);
    window.show()?;
    let find = |name| ElementHandle::find_by_accessible_label(&window, name).next();
    assert!(find("Live Text").is_none());
    let up = find("Increase video decoding threads").ok_or("Missing increase button")?;
    let down = find("Decrease video decoding threads").ok_or("Missing decrease button")?;
    up.invoke_accessible_default_action();
    assert_eq!(window.get_video_threads_text(), "1");
    down.invoke_accessible_default_action();
    down.invoke_accessible_default_action();
    assert_eq!(window.get_video_threads_text(), "0");
    window.set_video_threads_text("2147483647".into());
    up.invoke_accessible_default_action();
    assert_eq!(window.get_video_threads_text(), "2147483647");
    down.invoke_accessible_default_action();
    assert_eq!(window.get_video_threads_text(), "2147483646");

    window.set_live_text_available(true);
    update_timers_and_animations();
    find("Live Text")
        .ok_or("Missing Live Text route")?
        .invoke_accessible_default_action();
    assert_eq!(window.get_selected_video_section(), 1);
    find("Color and HDR")
        .ok_or("Missing Color and HDR route")?
        .invoke_accessible_default_action();
    assert_eq!(window.get_selected_video_section(), 2);
    update_timers_and_animations();

    let field = find("Target peak (nits)").ok_or("Missing target peak field")?;
    let peak = find("Override target peak").ok_or("Missing target peak switch")?;
    let vertical_center =
        |control: &ElementHandle| control.absolute_position().y + control.size().height / 2.0;
    assert!((vertical_center(&field) - vertical_center(&peak)).abs() <= 1.0);
    assert!(field.absolute_position().x + field.size().width <= 600.0);
    let master = find("Tone Mapping").ok_or("Missing tone mapping switch")?;
    let parameter = find("Override tone-mapping parameter").ok_or("Missing tuning switch")?;
    let video = window.global::<VideoSettingsState>();
    master.invoke_accessible_default_action();
    assert!(!video.get_tone_mapping_enabled());
    peak.invoke_accessible_default_action();
    parameter.invoke_accessible_default_action();
    assert!(!video.get_tone_mapping_target_peak_enabled());
    assert!(!video.get_tone_mapping_param_enabled());
    assert!(find("Tone mapping algorithm").is_some());

    master.invoke_accessible_default_action();
    peak.invoke_accessible_default_action();
    parameter.invoke_accessible_default_action();
    assert!(video.get_tone_mapping_target_peak_enabled());
    assert!(video.get_tone_mapping_param_enabled());
    find("Decoding")
        .ok_or("Missing Decoding route")?
        .invoke_accessible_default_action();
    assert_eq!(window.get_selected_video_section(), 0);
    window.hide()?;
    Ok(())
}

#[test]
fn narrow_audio_settings_keep_startup_volume_and_gapless_choices_operable()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    window.window().set_size(LogicalSize::new(600.0, 480.0));
    window.set_selected_pane(3);
    window.show()?;
    let audio = window.global::<crate::AudioSettingsState>();
    audio.set_audio_gapless_options(
        window
            .global::<riina_ui::MediaSettingsText>()
            .get_gapless_options(),
    );
    let find = |name| ElementHandle::find_by_accessible_label(&window, name).next();
    window.invoke_reveal_audio_section(1);
    update_timers_and_animations();
    let override_switch = find("Initial volume").ok_or("Missing startup volume switch")?;
    let input = find("Initial audio volume").ok_or("Missing startup volume input")?;
    assert!(input.absolute_position().x + input.size().width < 600.0);
    assert!((input.absolute_position().y - override_switch.absolute_position().y).abs() < 10.0);
    override_switch.invoke_accessible_default_action();
    assert!(audio.get_audio_initial_volume_enabled());
    assert!(!window.get_volume_boost());

    window.invoke_reveal_audio_section(2);
    update_timers_and_animations();
    assert_eq!(audio.get_audio_gapless_index(), 1);
    for (index, label) in [
        (
            2,
            "Strong. Keep the device open with the first file's format. Resample later files if needed.",
        ),
        (
            0,
            "Disabled. Reopen the audio device between files. There may be a short pause.",
        ),
        (
            1,
            "Weak. Keep the device open between files unless the decoded audio format changes.",
        ),
    ] {
        let card = find(label).ok_or("Missing gapless mode")?;
        assert!(card.absolute_position().y > 0.0);
        assert!(card.absolute_position().y + card.size().height < 480.0);
        card.invoke_accessible_default_action();
        assert_eq!(audio.get_audio_gapless_index(), index);
    }
    window.hide()?;
    Ok(())
}

#[test]
fn subtitle_settings_keep_related_fields_together_and_step_position()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    window.window().set_size(LogicalSize::new(600.0, 480.0));
    window.set_selected_pane(4);
    window.show()?;
    let field = |label: &str| {
        ElementHandle::find_by_accessible_label(&window, label)
            .next()
            .ok_or_else(|| format!("Missing subtitle control {label}"))
    };
    let same_row = |left: &str, right: &str| -> Result<(), Box<dyn std::error::Error>> {
        let left = field(left)?;
        let right = field(right)?;
        let start = left.absolute_position();
        let end = right.absolute_position();
        assert!((start.y - end.y).abs() <= 2.0);
        assert!(start.x + left.size().width <= end.x + 0.5);
        assert!(end.x + right.size().width <= 600.0);
        Ok(())
    };
    window.invoke_reveal_subtitle_section(2);
    update_timers_and_animations();
    same_row("Choose subtitle font", "Bold")?;
    same_row("Bold", "Italic")?;
    assert!(field("Subtitle background color").is_err());
    assert_eq!(
        ElementHandle::find_by_accessible_label(&window, "Subtitle shadow color").count(),
        1
    );
    let subtitles = window.global::<SubtitleSettingsState>();
    field("Bold")?.invoke_accessible_default_action();
    assert!(subtitles.get_subtitle_bold());
    assert!(!subtitles.get_subtitle_italic());

    window.invoke_reveal_subtitle_section(3);
    update_timers_and_animations();
    same_row("Horizontal alignment", "Vertical alignment")?;
    same_row("Horizontal subtitle margin", "Vertical subtitle margin")?;
    let increase = field("Increase subtitle vertical position")?;
    let decrease = field("Decrease subtitle vertical position")?;
    subtitles.set_subtitle_position_text("149".into());
    increase.invoke_accessible_default_action();
    increase.invoke_accessible_default_action();
    assert_eq!(subtitles.get_subtitle_position_text(), "150");
    decrease.invoke_accessible_default_action();
    assert_eq!(subtitles.get_subtitle_position_text(), "149");
    subtitles.set_subtitle_position_text("0".into());
    decrease.invoke_accessible_default_action();
    assert_eq!(subtitles.get_subtitle_position_text(), "0");
    window.hide()?;
    Ok(())
}

#[test]
fn search_finds_localized_and_live_choice_labels_without_changing_values()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let titles = |window: &PreferencesWindow, query: &str| {
        window.invoke_search_query_changed(query.into());
        window
            .get_search_results()
            .iter()
            .filter(|row| !row.is_header)
            .map(|row| row.title.to_string())
            .collect::<Vec<_>>()
    };

    let window = PreferencesWindow::new()?;
    connect(&window);
    for group in window.global::<SettingsSearchChoices>().get_groups().iter() {
        assert!(
            ENTRIES
                .iter()
                .any(|entry| entry.page_index == group.page_index
                    && entry.title == group.target.as_str()),
            "Choice group has no Settings search result: {}",
            group.target
        );
    }
    assert_eq!(
        titles(&window, "Reset speed"),
        ["Double click to", "Middle click to", "Right click to"]
    );
    assert!(titles(&window, "reset speed a-b loop").is_empty());
    assert_eq!(
        titles(&window, "right click reset speed"),
        ["Right click to"]
    );
    let result = window
        .get_search_results()
        .row_data(1)
        .ok_or("Missing mouse action")?;
    let control = window.global::<riina_ui::ControlSettingsState>();
    let selected = control.get_control_right_click_choice();
    window.invoke_search_result_activated(result.target);
    assert_eq!(window.get_selected_pane(), 6);
    assert_eq!(control.get_control_right_click_choice(), selected);

    let video = window.global::<VideoSettingsState>();
    let query = "fixture highlight knee";
    assert!(titles(&window, query).is_empty());
    video.set_tone_mapping_algorithm_options(ModelRc::new(VecModel::from(vec![query.into()])));
    assert_eq!(titles(&window, query), ["Tone mapping algorithm"]);
    video.set_tone_mapping_algorithm_options(ModelRc::default());
    assert!(titles(&window, query).is_empty());

    let audio = window.global::<riina_ui::AudioSettingsState>();
    audio.set_audio_device_options(ModelRc::new(VecModel::from(vec![
        "fixture desk speakers".into(),
    ])));
    assert_eq!(
        titles(&window, "fixture desk speakers"),
        ["Preferred audio device"]
    );
    audio.set_audio_device_options(ModelRc::default());
    assert!(titles(&window, "fixture desk speakers").is_empty());

    slint::select_bundled_translation("ru")?;
    let localized = PreferencesWindow::new()?;
    connect(&localized);
    let localized_titles = titles(&localized, "Сбросить скорость");
    slint::select_bundled_translation("en")?;
    assert_eq!(
        localized_titles,
        [
            "Двойной щелчок",
            "Правая кнопка мыши",
            "Средняя кнопка мыши"
        ]
    );
    Ok(())
}

#[test]
fn search_finds_settings_by_visible_localized_help() -> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    let results = |query: &str| {
        window.invoke_search_query_changed(query.into());
        window
            .get_search_results()
            .iter()
            .filter(|row| !row.is_header)
            .collect::<Vec<_>>()
    };
    connect(&window);
    let help = window.global::<SettingsHelpText>();
    for item in help.get_entries().iter() {
        assert!(
            ENTRIES.iter().any(|entry| {
                entry.page_index == item.page_index && entry.title == item.target.as_str()
            }),
            "Help text has no search target: {}",
            item.target
        );
    }
    for (query, expected) in [
        ("hardware decoder double the memory", "Hardware decoder"),
        ("ASS tags and styling", "Override level"),
        (
            "reenters buffering mode",
            "Seconds to buffer before restarting",
        ),
        ("key=value format", "Additional mpv options"),
        (
            "do not show this message again",
            "Restore Suppressed Alerts",
        ),
    ] {
        let rows = results(query);
        assert_eq!(rows.len(), 1, "{query}");
        assert_eq!(rows[0].title, expected);
    }
    assert!(results("double the memory most of the video filters").is_empty());
    assert!(results("highest-performance adapter").is_empty());
    window.set_force_dedicated_gpu_available(true);
    assert_eq!(
        results("highest-performance adapter")[0].title,
        "Force dedicated GPU"
    );

    slint::select_bundled_translation("ru")?;
    connect(&window);
    let translated = help.get_buffer_restart();
    let localized_rows = results(translated.as_str());
    slint::select_bundled_translation("en")?;
    assert!(!translated.contains("reenters buffering mode"));
    assert_eq!(localized_rows.len(), 1);
    assert_eq!(
        ENTRIES[usize::try_from(localized_rows[0].target)?].title,
        "Seconds to buffer before restarting"
    );
    Ok(())
}

#[test]
fn subtitle_search_exposes_only_the_active_provider_credential() {
    let index = build_index(&SearchLabels::new(), &[]);
    for (provider, query, credential) in [
        (0, "api key", Some("OpenSubtitles API key")),
        (1, "assrt token", Some("Assrt.net token")),
        (2, "assrt token", None),
    ] {
        let capabilities = SearchCapabilities {
            subtitle_provider: Some(provider),
            ..Default::default()
        };
        let rows = localized_results_for_query(query, &index, capabilities, &[]);
        assert!(rows.iter().any(|row| row.title == "Subtitle provider"));
        let actual = rows.iter().find(|row| {
            matches!(
                row.title.as_str(),
                "OpenSubtitles API key" | "Assrt.net token"
            )
        });
        assert_eq!(actual.map(|row| row.title.as_str()), credential);
    }
}

fn results_for_query(query: &str) -> Vec<PreferencesSearchResult> {
    localized_results_for_query(
        query,
        &build_index(&SearchLabels::new(), &[]),
        SearchCapabilities {
            platform_macos: true,
            live_text_available: true,
            force_dedicated_gpu_available: true,
            inactive_pause_available: true,
            suspend_pause_available: true,
            ..Default::default()
        },
        &[],
    )
}

fn item_results(query: &str) -> Vec<PreferencesSearchResult> {
    results_for_query(query)
        .into_iter()
        .filter(|result| !result.is_header)
        .collect()
}

#[test]
fn nested_search_results_follow_their_matching_ancestors() {
    let results = item_results("tone mapping");
    let path = results
        .iter()
        .map(|row| (row.title.as_str(), row.parent_name.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        path,
        [
            ("Tone Mapping", ""),
            ("Override target peak", "Tone Mapping"),
            ("Tone mapping algorithm", "Tone Mapping"),
            ("Override tone-mapping parameter", "Tone mapping algorithm"),
        ]
    );

    let child_only = item_results("bt2390");
    assert_eq!(child_only.len(), 1);
    assert_eq!(child_only[0].parent_name, "Tone Mapping");
}

#[test]
fn search_matches_case_insensitive_substrings_in_multiple_words() {
    let results = item_results("BOOST　200;");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].page_name, "Audio");
    assert_eq!(results[0].title, "Allow volume boost (up to 200%)");
}

#[test]
fn audio_preferences_search_into_their_matching_sections() {
    for (query, expected_section, title) in [
        ("threads driver", "Hardware", "Audio driver"),
        ("ReplayGain preamp", "Volume", "ReplayGain preamp (dB)"),
        ("gapless languages", "Other", "Preferred audio languages"),
    ] {
        let result = item_results(query);
        assert_eq!(result.len(), 1, "query: {query}");
        assert_eq!(result[0].page_name, "Audio");
        assert_eq!(result[0].section_name, expected_section);
        assert_eq!(result[0].title, title);
    }
}

#[test]
fn video_preferences_search_into_decoding_and_color_sections() {
    for (query, section) in [
        ("hardware decoder", "Decoding"),
        ("video threads", "Decoding"),
        ("OCR frame", "Live Text"),
        ("hdr bt2390", "Color and HDR"),
    ] {
        let result = item_results(query);
        assert_eq!(result.len(), 1, "query: {query}");
        assert_eq!(result[0].page_name, "Video");
        assert_eq!(result[0].section_name, section);
    }
}

#[test]
fn launch_action_is_searchable_in_general_behavior() {
    let results = item_results("open panel at launch");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].page_name, "General");
    assert_eq!(results[0].section_name, "Behavior");
    assert_eq!(results[0].title, "At launch");
}

#[test]
fn general_search_exposes_portable_playback_policies() {
    let index = build_index(&SearchLabels::new(), &[]);
    let macos = SearchCapabilities {
        platform_macos: true,
        ..Default::default()
    };
    let windows = SearchCapabilities {
        inactive_pause_available: true,
        suspend_pause_available: true,
        ..Default::default()
    };
    let rows = localized_results_for_query("legacy full screen", &index, macos, &[]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].title, "Use legacy full screen");
    assert_eq!(rows[1].section_name, "Behavior");
    assert!(localized_results_for_query("legacy full screen", &index, windows, &[]).is_empty());
    let rows = localized_results_for_query("machine goes to sleep", &index, windows, &[]);
    assert_eq!(rows[1].title, "Pause when machine goes to sleep");
    assert_eq!(rows[1].section_name, "Behavior");
    let rows = localized_results_for_query("window becomes inactive", &index, windows, &[]);
    assert_eq!(rows[1].title, "Window becomes inactive/active");
    assert_eq!(rows[1].section_name, "Behavior");
    for query in ["machine goes to sleep", "window becomes inactive"] {
        assert!(
            localized_results_for_query(query, &index, SearchCapabilities::default(), &[])
                .is_empty()
        );
    }
}

#[test]
fn dedicated_gpu_search_follows_the_native_renderer() {
    let index = build_index(&SearchLabels::new(), &[]);
    assert!(
        localized_results_for_query("dedicated GPU", &index, SearchCapabilities::default(), &[])
            .is_empty()
    );
    let rows = localized_results_for_query(
        "dedicated GPU",
        &index,
        SearchCapabilities {
            force_dedicated_gpu_available: true,
            ..Default::default()
        },
        &[],
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].title, "Force dedicated GPU");
}

#[test]
fn localized_general_results_reveal_their_controls() -> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    window
        .window()
        .set_size(slint::LogicalSize::new(600.0, 480.0));
    window.show()?;
    let general = window.global::<GeneralSettingsState>();
    for (locale, query, page, section, title, artwork) in [
        (
            "ru",
            "историю воспроизведения",
            "Основные",
            "История",
            "Сохранять историю воспроизведения",
            "Показывать обложку в режиме музыки",
        ),
        (
            "ar",
            "حفظ سجل التشغيل",
            "عام",
            "السجل",
            "حفظ سجل التشغيل",
            "إظهار غلاف الألبوم في وضع الموسيقى",
        ),
    ] {
        slint::select_bundled_translation(locale)?;
        connect(&window);
        window.set_selected_pane(2);
        window.invoke_search_query_changed(query.into());
        let rows = window.get_search_results();
        assert_eq!(
            rows.row_data(0).ok_or("Missing search group")?.page_name,
            page
        );
        let (index, row) = rows
            .iter()
            .enumerate()
            .find(|(_, row)| row.title == title)
            .ok_or("Missing localized history setting")?;
        assert_eq!(row.section_name, section);
        window.set_selected_search_index(i32::try_from(index)?);
        window.invoke_search_selection_activated();
        slint::platform::update_timers_and_animations();
        assert_eq!(window.get_selected_pane(), 0);
        assert!(
            (window.get_general_scroll_position() - window.get_general_history_target()).abs()
                < 0.5
        );

        general.set_when_media_opened_expanded(false);
        window.invoke_search_query_changed("album artwork".into());
        let row = window
            .get_search_results()
            .iter()
            .find(|row| row.title == artwork)
            .ok_or("Missing localized artwork setting for English alias")?;
        window.invoke_search_result_activated(row.target);
        assert!(general.get_when_media_opened_expanded());
        assert!(
            (window.get_general_scroll_position() - window.get_general_media_opened_target()).abs()
                < 0.5
        );
    }
    slint::select_bundled_translation("en")?;
    window.hide()?;
    Ok(())
}

#[test]
fn localized_media_results_open_live_sections() -> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    window
        .window()
        .set_size(slint::LogicalSize::new(600.0, 480.0));
    window.show()?;

    for (locale, suppression, peak, languages) in [
        (
            "ru",
            "сообщение о перемотке",
            "пиковую яркость",
            "предпочтительные языки",
        ),
        ("ar", "رسائل التنقل", "ذروة السطوع", "اللغات المفضّلة"),
    ] {
        slint::select_bundled_translation(locale)?;
        window.set_platform_macos(locale == "ru");
        window.set_live_text_available(false);
        connect(&window);
        window.invoke_search_query_changed("selectable frame text".into());
        assert_eq!(window.get_search_results().row_count(), 0);
        window.set_live_text_available(true);
        window.invoke_search_query_changed("selectable frame text".into());
        assert_eq!(window.get_search_results().row_count(), 2);
        window.set_live_text_available(locale == "ru");
        window.set_osd_suppression_expanded(false);

        for (query, page) in [(suppression, 1), (peak, 2), (languages, 3)] {
            window.invoke_search_query_changed(query.into());
            let row = window
                .get_search_results()
                .iter()
                .find(|row| !row.is_header && row.page_index == page)
                .ok_or("Missing localized Settings result")?;
            window.invoke_search_result_activated(row.target);
            slint::platform::update_timers_and_animations();
            assert_eq!(window.get_selected_pane(), page);
            match page {
                1 => {
                    assert!(!row.parent_name.is_empty());
                    assert_ne!(row.parent_name, "Suppress messages for:");
                    assert!(window.get_osd_suppression_expanded());
                    assert_eq!(window.get_selected_interface_section(), 3);
                }
                2 => {
                    assert_eq!(window.get_selected_video_section(), 2);
                    assert!(
                        ElementHandle::find_by_accessible_label(&window, row.title.as_str())
                            .next()
                            .is_some()
                    );
                }
                _ => assert_eq!(window.get_selected_audio_section(), 2),
            }
        }
    }
    slint::select_bundled_translation("en")?;
    window.hide()?;
    Ok(())
}

#[test]
fn interface_preferences_search_into_their_matching_sections() {
    for (query, section) in [
        ("system appearance", "Appearance"),
        ("liquid glass", "Appearance"),
        ("compact interface", "Appearance"),
        ("initial window size", "Window"),
        ("initial window position", "Window"),
        ("video size", "Window"),
        ("physical resolution", "Window"),
        ("stay above other windows", "Window"),
        ("title bar pin status", "Window"),
        ("osc position", "On-Screen Controller"),
        ("auto hide controls", "On-Screen Controller"),
        ("chapter position in progress bar", "On-Screen Controller"),
        ("overlay display messages", "On-Screen Display"),
        ("pip minimize main window", "Picture-in-Picture"),
        ("automatically pause playback pip", "Picture-in-Picture"),
        ("toggle by minimizing window", "Picture-in-Picture"),
        ("only for video files pip", "Picture-in-Picture"),
    ] {
        let result = item_results(query);
        assert_eq!(result.len(), 1, "query: {query}");
        assert_eq!(result[0].page_name, "Interface");
        assert_eq!(result[0].section_name, section);
    }
}

#[test]
fn search_groups_hits_in_reference_page_order() {
    let results = results_for_query("subtitle");
    let pages = results
        .iter()
        .filter(|result| result.is_header)
        .map(|result| result.page_name.to_string())
        .collect::<Vec<_>>();
    assert_eq!(pages, ["General", "Subtitles"]);
}

#[test]
fn localized_subtitle_network_and_control_results_reveal_settings()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    window
        .window()
        .set_size(slint::LogicalSize::new(600.0, 480.0));
    window.show()?;
    let subtitles = window.global::<crate::SubtitleSettingsState>();
    for (locale, paths, seeking, mouse) in [
        (
            "ru",
            "искать также в этих папках",
            "показывать значок при перемотке",
            "правая кнопка мыши",
        ),
        (
            "ar",
            "البحث أيضًا في هذه المجلدات",
            "إظهار المؤشر عند التنقل",
            "النقر بالزر الأيمن",
        ),
    ] {
        slint::select_bundled_translation(locale)?;
        connect(&window);
        subtitles.set_subtitle_auto_load_advanced_expanded(false);

        for (query, page) in [(paths, 4), (seeking, 5), (mouse, 6)] {
            window.invoke_search_query_changed(query.into());
            let row = window
                .get_search_results()
                .iter()
                .find(|row| !row.is_header && row.page_index == page)
                .ok_or("Missing localized Settings result")?;
            window.invoke_search_result_activated(row.target);
            slint::platform::update_timers_and_animations();
            assert_eq!(window.get_selected_pane(), page);
            match page {
                4 => {
                    assert!(subtitles.get_subtitle_auto_load_advanced_expanded());
                    assert_eq!(window.get_selected_subtitle_section(), 0);
                }
                5 => {
                    assert_eq!(window.get_selected_network_section(), 0);
                    assert!((window.get_network_scroll_position() + 330.0).abs() < 0.5);
                }
                _ => assert!((window.get_control_scroll_position() + 158.0).abs() < 0.5),
            }
        }
        window.invoke_search_query_changed("scroll audio volume".into());
        let row = window
            .get_search_results()
            .iter()
            .find(|row| !row.is_header && row.page_index == 6)
            .ok_or("Missing Control result for English alias")?;
        window.invoke_search_result_activated(row.target);
        assert!((window.get_control_scroll_position() + 246.0).abs() < 0.5);
    }
    slint::select_bundled_translation("en")?;
    window.hide()?;
    Ok(())
}

#[test]
fn localized_key_binding_advanced_plugin_and_utility_search_reveals_controls()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    let height = 480.0;
    window
        .window()
        .set_size(slint::LogicalSize::new(600.0, height));
    let advanced_end = height
        - window
            .global::<riina_ui::AdvancedSettingsState>()
            .get_content_height();
    window
        .global::<riina_ui::KeyBindingSettingsState>()
        .set_key_binding_rows(ModelRc::new(VecModel::from(
            vec![riina_ui::KeyBindingRow::default(); 20],
        )));
    window.show()?;
    for (locale, raw_values, options, install, thumbnails) in [
        (
            "ru",
            "показывать исходные значения",
            "дополнительные параметры mpv",
            "локальный пакет",
            "очистить кэш эскизов",
        ),
        (
            "ar",
            "عرض القيم الأصلية",
            "خيارات mpv الإضافية",
            "تثبيت حزمة محلية",
            "مسح ذاكرة الصور المصغّرة",
        ),
    ] {
        slint::select_bundled_translation(locale)?;
        connect(&window);
        let targets = [
            (raw_values, 7, -450.0),
            (options, 8, advanced_end),
            (install, 9, 0.0),
            (thumbnails, 10, -220.0),
        ];
        for (query, page, expected) in targets {
            window.invoke_search_query_changed(query.into());
            let row = window
                .get_search_results()
                .iter()
                .find(|row| !row.is_header && row.page_index == page)
                .ok_or("Missing localized Settings result")?;
            window.invoke_search_result_activated(row.target);
            slint::platform::update_timers_and_animations();
            assert_eq!(window.get_selected_pane(), page);
            let scroll = match page {
                7 => window.get_key_binding_scroll_position(),
                8 => window.get_advanced_scroll_position(),
                9 => window.get_plugin_scroll_position(),
                _ => window.get_utilities_scroll_position(),
            };
            assert!((scroll - expected).abs() < 0.5);
        }
    }
    slint::select_bundled_translation("en")?;
    window.hide()?;
    Ok(())
}

#[test]
fn network_cache_controls_are_searchable_in_the_cache_section() {
    let results = item_results("buffer before playback");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].page_name, "Network");
    assert_eq!(results[0].section_name, "Cache");
    assert_eq!(results[0].title, "Buffer before starting playback");
}

#[test]
fn connection_controls_are_searchable_in_the_network_section() {
    let result = item_results("RTSP transport");
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].page_name, "Network");
    assert_eq!(result[0].section_name, "Network");
    assert_eq!(result[0].title, "RTSP transport");
}

#[test]
fn online_video_options_are_searchable_in_their_reference_subsection() {
    let result = item_results("yt-dlp raw options");
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].page_name, "Network");
    assert_eq!(result[0].section_name, "Online Videos (yt-dlp)");
    assert_eq!(result[0].title, "Raw options");
}

#[test]
fn utility_actions_are_searchable_on_their_reference_page() {
    for (query, expected_title) in [
        (
            "watch later resume position",
            "Clear Saved Playback Progress",
        ),
        ("hidden notifications", "Restore Suppressed Alerts"),
        ("clear thumbnail cache", "Clear Thumbnail Cache"),
    ] {
        let result = item_results(query);
        assert_eq!(result.len(), 1, "query: {query}");
        assert_eq!(result[0].page_name, "Utilities");
        assert_eq!(result[0].title, expected_title);
    }
    let results = item_results("thumbnail cache");
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].title, "Maximum cache size");
    assert_eq!(results[1].title, "Clear Thumbnail Cache");
}

#[test]
fn subtitle_results_include_online_controls_in_section_order() {
    let subtitle_items = results_for_query("subtitle")
        .into_iter()
        .filter(|result| {
            result.page_index == 4
                && matches!(
                    result.section_name.as_str(),
                    "Auto Load" | "Online Subtitles"
                )
        })
        .map(|result| result.title.to_string())
        .collect::<Vec<_>>();
    assert_eq!(
        subtitle_items,
        [
            "Advanced",
            "Search paths",
            "Subtitle matching mode",
            "Automatic subtitle search",
            "Subtitle provider",
            "OpenSubtitles API key",
        ]
    );
    let assrt_items = results_for_query("assrt")
        .into_iter()
        .filter(|result| !result.is_header && result.page_index == 4)
        .map(|result| result.title.to_string())
        .collect::<Vec<_>>();
    assert_eq!(assrt_items, ["Subtitle provider", "Assrt.net token"]);
    let shooter_items = results_for_query("shooter")
        .into_iter()
        .filter(|result| !result.is_header && result.page_index == 4)
        .map(|result| result.title.to_string())
        .collect::<Vec<_>>();
    assert_eq!(shooter_items, ["Subtitle provider"]);
}

#[test]
fn empty_and_unmatched_queries_have_no_rows() {
    assert!(results_for_query(" ; ").is_empty());
    assert!(results_for_query("unsupported-control-xyz").is_empty());
}

#[test]
fn subtitle_preferences_search_into_their_matching_sections() {
    let border = item_results("border");
    assert_eq!(border.len(), 2);
    assert_eq!(border[0].title, "Border");
    assert_eq!(border[1].title, "Border Style");
    assert!(
        border
            .iter()
            .all(|row| row.section_name == "Text Subtitles")
    );
    for (query, section) in [
        ("priority keywords", "Auto Load"),
        ("search paths", "Auto Load"),
        ("vertical position", "Position"),
    ] {
        let result = item_results(query);
        assert_eq!(result.len(), 1, "query: {query}");
        assert_eq!(result[0].section_name, section);
    }
}

#[test]
fn keyboard_search_navigation_skips_page_headers_and_stays_in_bounds() {
    let results = results_for_query("subtitle");
    let next = |current, direction| {
        next_selectable_index(results.len(), current, direction, |index| {
            !results[index].is_header
        })
    };
    assert_eq!(next(None, 1), Some(1));
    assert_eq!(next(Some(1), 1), Some(3));
    assert_eq!(next(Some(3), -1), Some(1));
    assert_eq!(next(Some(3), 0), Some(3));
    let last = results
        .iter()
        .rposition(|result| !result.is_header)
        .unwrap();
    assert_eq!(next(Some(last), 1), Some(last));
    assert_eq!(next(Some(1), -1), Some(1));
}
