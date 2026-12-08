use super::*;
use crate::selection_keys::SelectionKeys;
use i_slint_backend_testing::ElementHandle;
use riina_test_support::TempDir;
use riina_ui::{LogExportScope, LogNavigation};
use slint::{
    LogicalSize, Model,
    platform::{Key, WindowEvent, update_timers_and_animations},
};
use std::{error::Error, fs, io::Write};

#[test]
fn inline_save_options_expose_the_filtered_action_and_return_focus() -> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = LogViewerWindow::new()?;
    window.on_use_inline_save_menu(|| true);
    let saves = Rc::new(RefCell::new(Vec::new()));
    let recorded = saves.clone();
    window.on_save_logs(move |scope| recorded.borrow_mut().push(scope));
    window.window().set_size(LogicalSize::new(980.0, 620.0));
    window.show()?;

    let trigger = ElementHandle::find_by_accessible_label(&window, "Log Save Options")
        .next()
        .ok_or("Log Save Options was not exposed")?;
    let filtered = || ElementHandle::find_by_accessible_label(&window, "Save Filtered").next();
    let press = |key: slint::SharedString| {
        window
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text: key.clone() });
        window
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text: key });
        update_timers_and_animations();
    };

    trigger.invoke_accessible_default_action();
    update_timers_and_animations();
    assert!(filtered().is_some());
    press(Key::Escape.into());
    assert!(filtered().is_none());
    assert!(saves.borrow().is_empty());

    press(Key::Return.into());
    assert!(filtered().is_some());
    press(Key::Return.into());
    assert!(filtered().is_none());
    assert_eq!(*saves.borrow(), [LogExportScope::Filtered]);

    trigger.invoke_accessible_default_action();
    update_timers_and_animations();
    filtered()
        .ok_or("Save Filtered was not exposed")?
        .invoke_accessible_default_action();
    update_timers_and_animations();
    assert_eq!(*saves.borrow(), [LogExportScope::Filtered; 2]);
    assert!(filtered().is_none());
    window.hide()?;
    Ok(())
}

#[test]
fn viewer_combines_filters_retains_selected_rows_and_snapshots_output() -> Result<(), Box<dyn Error>>
{
    i_slint_backend_testing::init_no_event_loop();
    let dir = TempDir::new("log-viewer")?;
    let preferences = dir.path().join("preferences.json");
    let application = dir.path().join("riina.log");
    let engine = dir.path().join("native-player.log");
    let startup = "2026-11-24T09:11:00Z INFO [player] Device ready";
    let decoder = "[0.2][warn][demux] Device wake";
    fs::write(&application, format!("{startup}\n"))?;
    fs::write(&engine, format!("{decoder}\n[0.3][v][core] packet read\n"))?;
    let window = LogViewerWindow::new()?;
    let mut view = View::new(&window, &preferences);
    view.refresh(&window, true);
    let model = window.get_rows();
    assert_eq!(window.get_rows().row_count(), 3);
    assert_eq!(
        window
            .get_rows()
            .row_data(0)
            .ok_or("Missing startup")?
            .timestamp,
        "2026-11-24T09:11:00Z"
    );

    window.set_feedback_text("Logs saved".into());
    view.toggle_subsystem(&window, "player");
    assert!(window.get_feedback_text().is_empty());
    view.toggle_subsystem(&window, "demux");
    assert_eq!(window.get_rows().row_count(), 2);
    window.set_search_text("DEMUX".into());
    view.render(&window);
    assert_eq!(window.get_rows().row_count(), 0);
    window.set_search_text("dEvIcE".into());
    window.set_level_index(3);
    view.render(&window);
    assert_eq!(window.get_rows().row_count(), 1);
    assert_eq!(
        view.export(&window, LogExportScope::Filtered),
        format!("{decoder}\n")
    );
    assert_eq!(
        view.export(&window, LogExportScope::Complete)
            .lines()
            .count(),
        3
    );

    window.set_level_index(0);
    view.render(&window);
    view.select(&window, 0, SelectionKeys::PLAIN);
    view.navigate(&window, LogNavigation::Next, true);
    assert_eq!(view.copy(-1), format!("{startup}\n{decoder}\n"));
    view.select(
        &window,
        0,
        SelectionKeys {
            add: true,
            ..SelectionKeys::PLAIN
        },
    );
    assert_eq!(view.copy(-1), format!("{decoder}\n"));
    assert_eq!(view.copy(0), format!("{startup}\n"));

    let mut append = fs::OpenOptions::new().append(true).open(&application)?;
    append.write_all(b"2026-11-24T09:11:01Z WARN [player] Device reset\n")?;
    view.refresh(&window, false);
    assert_eq!(window.get_rows().row_count(), 3);
    assert!(window.get_rows() == model);
    assert_eq!(view.copy(-1), format!("{decoder}\n"));
    view.clear_subsystems(&window);
    window.set_search_text("".into());
    view.render(&window);
    view.select_all(&window);
    assert_eq!(
        view.export(&window, LogExportScope::Complete),
        view.copy(-1)
    );
    fs::write(&engine, b"[0.1][info][decode] reload\n")?;
    view.refresh(&window, false);
    assert_eq!(view.copy(-1).lines().count(), 2);
    assert_eq!(window.get_rows().row_count(), 3);

    window.set_search_text("late".into());
    assert!(view.export(&window, LogExportScope::Filtered).is_empty());
    let late = "[0.2][info][decode] late record";
    fs::OpenOptions::new()
        .append(true)
        .open(&engine)?
        .write_all(format!("{late}\n").as_bytes())?;
    assert_eq!(
        export::confirmed_records(&mut view, &window, LogExportScope::Filtered),
        format!("{late}\n")
    );
    assert_eq!(
        export::confirmed_records(&mut view, &window, LogExportScope::Complete)
            .lines()
            .count(),
        4
    );
    assert!(
        window
            .get_status_text()
            .contains("All Subsystems · All Levels · 1 of 4")
    );
    Ok(())
}

#[test]
fn log_rows_reflow_and_navigation_follows_the_measured_end() -> Result<(), Box<dyn Error>> {
    let (session, dir) = log_with_long_messages()?;
    let window = session.window.as_ref();
    let mut view = session.view.borrow_mut();
    let surface = window.window();
    surface.set_size(LogicalSize::new(900.0, 420.0));
    let viewport = ElementHandle::find_by_accessible_label(window, "Log entries")
        .next()
        .expect("Log viewport was not available");
    let bottom = |element: &ElementHandle| element.absolute_position().y + element.size().height;
    let last = ElementHandle::find_by_accessible_label(window, "info core record 35")
        .next()
        .expect("Opening the viewer did not reveal the newest record");
    assert!((bottom(&last) - bottom(&viewport)).abs() <= 2.0);
    assert!(window.get_follow_latest());

    view.navigate(window, LogNavigation::First, false);
    let long = format!(
        "info core {}",
        "A long decoder diagnostic. ".repeat(22).trim_end()
    );
    let height_at_width = |width| {
        surface.set_size(LogicalSize::new(width, 420.0));
        ElementHandle::find_by_accessible_label(window, long.as_str())
            .next()
            .expect("First log row was not available")
            .size()
            .height
    };
    let narrow = height_at_width(900.0);
    let wide = height_at_width(1420.0);
    assert!(
        narrow > wide && wide > 21.0,
        "Row heights: {narrow}, {wide}"
    );
    let divider = ElementHandle::find_by_accessible_label(window, "Subsystem column width")
        .next()
        .expect("Subsystem divider was not available");
    divider.set_accessible_value("240");
    assert_eq!(divider.accessible_value().as_deref(), Some("200"));

    view.navigate(window, LogNavigation::Last, false);
    let last = ElementHandle::find_by_accessible_label(window, "info core record 35")
        .next()
        .expect("End did not reach the last row");
    assert_eq!(last.accessible_item_selected(), Some(true));
    assert!((bottom(&last) - bottom(&viewport)).abs() <= 2.0);
    assert!(window.get_follow_latest());

    window.set_follow_latest(false);
    let log = dir.path().join("native-player.log");
    fs::OpenOptions::new()
        .append(true)
        .open(&log)?
        .write_all(b"[0.4][info][core] newest\n")?;
    view.refresh(window, false);
    let newest = ElementHandle::find_by_accessible_label(window, "info core newest")
        .next()
        .expect("Follow Latest did not show the appended row");
    assert!((bottom(&newest) - bottom(&viewport)).abs() <= 2.0);
    assert!(window.get_follow_latest());
    assert!(view.copy(-1).contains("record 35"));

    view.navigate(window, LogNavigation::First, false);
    assert!(!window.get_follow_latest());
    fs::OpenOptions::new()
        .append(true)
        .open(log)?
        .write_all(b"[0.5][info][core] newest again\n")?;
    view.refresh(window, false);
    assert!(!window.get_follow_latest());
    assert!(
        ElementHandle::find_by_accessible_label(window, long.as_str())
            .next()
            .is_some()
    );
    window.hide()?;
    Ok(())
}

fn log_with_long_messages() -> Result<(Session, TempDir), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let dir = TempDir::new("log-message-wrap")?;
    let log = dir.path().join("native-player.log");
    let mut file = fs::File::create(log)?;
    for index in 0..36 {
        let message = if index % 3 == 0 {
            "A long decoder diagnostic. ".repeat(22)
        } else {
            format!("record {index}")
        };
        writeln!(file, "[0.2][info][core] {}", message.trim_end())?;
    }
    let owner = Rc::new(ApplicationLogViewer::default());
    owner.show(None, &dir.path().join("preferences.json"), LogLevel::Debug)?;
    let session = owner
        .session
        .borrow()
        .clone()
        .ok_or("Viewer did not open")?;
    Ok((session, dir))
}

#[test]
fn player_commands_share_a_viewer_that_only_polls_while_visible() -> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let dir = TempDir::new("log-viewer-window")?;
    let preferences = dir.path().join("preferences.json");
    let log = dir.path().join("native-player.log");
    fs::write(&log, b"[0.1][info][core] first\n[0.2][warn][core] par")?;
    let first = PlayerWindow::new()?;
    let second = PlayerWindow::new()?;
    let owner = Rc::new(ApplicationLogViewer::default());
    owner.connect(&first, &preferences, LogLevel::Debug);
    owner.connect(&second, &preferences, LogLevel::Debug);
    assert!(owner.session.borrow().is_none());
    owner.show(None, &preferences, LogLevel::Debug)?;
    let window = owner
        .session
        .borrow()
        .as_ref()
        .ok_or("Viewer did not open")?
        .window
        .clone();
    assert_eq!(window.get_rows().row_count(), 1);
    assert!(owner.timer.running());

    window.set_save_in_progress(true);
    window.window().dispatch_event(WindowEvent::CloseRequested);
    assert!(window.window().is_visible());
    assert!(owner.timer.running());
    window.set_save_in_progress(false);
    window.window().dispatch_event(WindowEvent::CloseRequested);
    assert!(!owner.timer.running());
    assert!(!window.window().is_visible());
    fs::OpenOptions::new()
        .append(true)
        .open(&log)?
        .write_all(b"tial\n")?;
    i_slint_backend_testing::mock_elapsed_time(REFRESH_INTERVAL);
    assert_eq!(window.get_rows().row_count(), 1);
    second.menu_actions().invoke_show_log_viewer();
    assert!(window.window().is_visible());
    assert_eq!(window.get_rows().row_count(), 2);
    assert!(window.get_rows().iter().any(|row| row.message == "partial"));
    drop(first);
    assert!(window.window().is_visible());
    window.hide()?;
    i_slint_backend_testing::mock_elapsed_time(REFRESH_INTERVAL);
    assert!(!owner.timer.running());
    Ok(())
}
