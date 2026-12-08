use super::*;

#[test]
fn indexed_controls_have_one_visible_outline_in_a_short_settings_window()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    window.window().set_size(LogicalSize::new(600.0, 480.0));
    window
        .global::<riina_ui::Platform>()
        .set_kind(riina_ui::PlatformKind::Macos);
    window.set_live_text_available(true);
    window.set_force_dedicated_gpu_available(true);
    window.general_settings().set_inactive_pause_available(true);
    window.general_settings().set_suspend_pause_available(true);
    window
        .key_binding_settings()
        .set_key_binding_rows(riina_ui::row_model(vec![
            riina_ui::KeyBindingRow::default();
            20
        ]));
    let subtitles = window.subtitle_settings();
    window.show()?;
    connect(&window);

    for (index, entry) in entries::all().enumerate() {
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
        let message = || {
            format!(
                "{} / {} / {}",
                entry.page,
                entry.section.label(),
                entry.title
            )
        };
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
    let audio = window.audio_settings();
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
    let audio = window.audio_settings();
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
    let subtitles = window.subtitle_settings();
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
            entries::all().any(|entry| entry.page_index == group.page_index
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
    video.set_tone_mapping_algorithm_options(riina_ui::row_model(vec![query.into()]));
    assert_eq!(titles(&window, query), ["Tone mapping algorithm"]);
    video.set_tone_mapping_algorithm_options(ModelRc::default());
    assert!(titles(&window, query).is_empty());

    let audio = window.audio_settings();
    audio.set_audio_device_options(riina_ui::row_model(vec!["fixture desk speakers".into()]));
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
            entries::all().any(|entry| {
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
        entries::all()
            .nth(usize::try_from(localized_rows[0].target)?)
            .ok_or("Missing localized search target")?
            .title,
        "Seconds to buffer before restarting"
    );
    Ok(())
}

/// The catalogue is written by hand beside the markup. Every page must be a
/// Settings route and every revealed entry must show a control with its title.
#[test]
fn catalogue_titles_and_pages_exist_in_the_settings_markup()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    window.window().set_size(LogicalSize::new(600.0, 480.0));
    window
        .global::<riina_ui::Platform>()
        .set_kind(riina_ui::PlatformKind::Macos);
    window.set_live_text_available(true);
    window.set_force_dedicated_gpu_available(true);
    let general = window.general_settings();
    general.set_inactive_pause_available(true);
    general.set_suspend_pause_available(true);
    let subtitles = window.subtitle_settings();
    window.show()?;
    connect(&window);

    let mut missing = Vec::new();
    let mut pages = std::collections::BTreeSet::new();
    for (index, entry) in entries::all().enumerate() {
        if pages.insert(entry.page)
            && !ElementHandle::find_by_accessible_label(&window, entry.page)
                .any(|element| element.accessible_role() == Some(AccessibleRole::Button))
        {
            missing.push(format!("page {}", entry.page));
        }
        subtitles.set_open_subtitles_provider_index(i32::from(entry.title == "Assrt.net token"));
        window.invoke_search_query_changed(entry.title.into());
        window.invoke_search_result_activated(i32::try_from(index)?);
        update_timers_and_animations();
        let found = ElementHandle::find_by_accessible_label(&window, entry.title)
            .next()
            .is_some();
        let described =
            DESCRIBED_TITLES.contains(&(entry.page, entry.section.label(), entry.title));
        if found == described {
            missing.push(format!(
                "{} / {} / {}",
                entry.page,
                entry.section.label(),
                entry.title
            ));
        }
    }
    window.hide()?;
    assert!(
        missing.is_empty(),
        "Catalogue titles out of step with the Settings markup (listed entries must \
         stay absent; others must be present):\n{}",
        missing.join("\n")
    );
    Ok(())
}

/// Search titles that describe a control in words of their own, such as a
/// grouped choice or a value row, instead of repeating its visible label.
const DESCRIBED_TITLES: &[(&str, &str, &str)] = &[
    ("Interface", "Appearance", "Platform Materials"),
    ("Interface", "Appearance", "Compact interface"),
    ("Interface", "Window", "Resize window to"),
    ("Interface", "On-Screen Controller", "Floating, Top, Bottom"),
    (
        "Interface",
        "On-Screen Display",
        "Suppress file-start messages",
    ),
    (
        "Interface",
        "On-Screen Display",
        "Suppress pause and resume messages",
    ),
    ("Interface", "On-Screen Display", "Suppress seek messages"),
    ("Interface", "On-Screen Display", "Suppress speed messages"),
    ("Interface", "On-Screen Controller", "Auto hide after"),
    ("Interface", "On-Screen Display", "Auto hide after"),
    ("Interface", "On-Screen Display", "Text size"),
    (
        "Interface",
        "Picture-in-Picture",
        "Toggle by minimizing the window",
    ),
    ("Audio", "Hardware", "DTS-HD"),
    ("Audio", "Hardware", "E-AC-3"),
    ("Audio", "Hardware", "TrueHD"),
    ("Audio", "Other", "Preferred audio languages"),
    ("Subtitles", "Auto Load", "Subtitle matching mode"),
    ("Subtitles", "Auto Load", "Priority keywords"),
    ("Subtitles", "Auto Load", "Search paths"),
    ("Subtitles", "Text Subtitles", "Font and size"),
    ("Subtitles", "Other", "Preferred language"),
    ("Subtitles", "Online Subtitles", "Subtitle provider"),
    ("Subtitles", "Online Subtitles", "Automatic subtitle search"),
];
