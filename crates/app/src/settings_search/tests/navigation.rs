use super::*;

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
