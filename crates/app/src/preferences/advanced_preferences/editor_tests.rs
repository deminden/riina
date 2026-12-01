use super::{current_window, install_window};
use crate::{AdvancedSettingsState, PreferencesWindow, preference_store::Writer};
use i_slint_backend_testing::{AccessibleRole, ElementHandle, testing_backend::mock_elapsed_time};
use riina_core::{Preferences, advanced_preferences::MpvOption};
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize, Model, SharedString,
    platform::{Clipboard, Key, PointerEventButton, WindowEvent, update_timers_and_animations},
    private_unstable_api::re_exports::WindowInner,
};
use std::{cell::Cell, error::Error, rc::Rc};

#[test]
fn config_path_edits_and_browse_work_before_the_directory_is_enabled() -> Result<(), Box<dyn Error>>
{
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    let initial = riina_core::advanced_preferences::Settings {
        enabled: true,
        ..Default::default()
    };
    install_window(&window, &initial);
    let writes = Rc::new(Cell::new(0));
    let observed = writes.clone();
    window.on_advanced_settings_changed(move || observed.set(observed.get() + 1));
    let browses = Rc::new(Cell::new(None));
    let observed = browses.clone();
    let writes_before_browse = writes.clone();
    window.on_advanced_choose_config_directory(move || {
        observed.set(Some(writes_before_browse.get()))
    });

    let view = window.window();
    view.set_size(LogicalSize::new(600.0, 480.0));
    window.set_selected_pane(8);
    window.set_advanced_scroll_position(-260.0);
    window.show()?;
    update_timers_and_animations();
    let control = |label| {
        ElementHandle::find_by_accessible_label(&window, label)
            .next()
            .unwrap()
    };
    let field = control("mpv config directory");
    let browse = control("Choose mpv config directory");
    assert!(field.size().width >= 60.0);
    assert!(field.absolute_position().x + field.size().width <= browse.absolute_position().x);
    let press = |text: SharedString| {
        view.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        view.dispatch_event(WindowEvent::KeyReleased { text });
        update_timers_and_animations();
    };
    let replace = |text: &str| {
        field.mock_single_click(PointerEventButton::Left);
        view.dispatch_event(WindowEvent::KeyPressed {
            text: Key::Control.into(),
        });
        press("a".into());
        view.dispatch_event(WindowEvent::KeyReleased {
            text: Key::Control.into(),
        });
        press(text.into());
    };
    replace("discard");
    press(Key::Escape.into());
    assert_eq!(
        field.accessible_value().as_deref(),
        Some(initial.config_directory.as_str())
    );
    assert_eq!(writes.get(), 0);

    let path = "/profile/".repeat(18);
    replace(&path);
    assert_eq!(current_window(&window)?, initial);
    press(Key::Tab.into());
    assert_eq!(current_window(&window)?.config_directory, path);
    assert_eq!(writes.get(), 1);
    assert_eq!(browses.get(), None);

    replace("/profile/picked-later");
    browse.mock_single_click(PointerEventButton::Left);
    update_timers_and_animations();
    let saved = current_window(&window)?;
    assert_eq!(saved.config_directory, "/profile/picked-later");
    assert!(!saved.use_config_directory);
    assert_eq!(writes.get(), 2);
    assert_eq!(browses.get(), Some(2));

    replace("/profile/mpv");
    press(Key::Return.into());
    assert_eq!(current_window(&window)?.config_directory, "/profile/mpv");
    assert_eq!(writes.get(), 3);
    window.hide()?;
    Ok(())
}

#[test]
fn option_pair_paste_commits_once_and_ordinary_edits_follow_focus() -> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    install_window(
        &window,
        &riina_core::advanced_preferences::Settings {
            enabled: true,
            user_options: vec![MpvOption {
                name: "volume".into(),
                value: "55".into(),
            }],
            ..Default::default()
        },
    );
    let writes = Rc::new(Cell::new(0));
    let observed = writes.clone();
    window.on_settings_changed(move || observed.set(observed.get() + 1));

    let view = window.window();
    view.set_size(LogicalSize::new(720.0, 550.0));
    window.show()?;
    window.set_selected_pane(8);
    window.set_advanced_scroll_position(-210.0);
    update_timers_and_animations();
    let cell = |label| {
        ElementHandle::find_by_accessible_label(&window, label)
            .find(|element| element.accessible_role() == Some(AccessibleRole::TextInput))
            .unwrap()
    };
    let click = |label| {
        cell(label).mock_single_click(PointerEventButton::Left);
        update_timers_and_animations();
    };
    let clipboard = |text| {
        WindowInner::from_pub(view)
            .context()
            .platform()
            .set_clipboard_text(text, Clipboard::DefaultClipboard);
    };
    let press = |text: SharedString| {
        view.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        view.dispatch_event(WindowEvent::KeyReleased { text });
        update_timers_and_animations();
    };
    let control = |text: SharedString| {
        view.dispatch_event(WindowEvent::KeyPressed {
            text: Key::Control.into(),
        });
        press(text);
        view.dispatch_event(WindowEvent::KeyReleased {
            text: Key::Control.into(),
        });
    };
    let row = || current_window(&window).unwrap().user_options.remove(0);

    click("Key");
    assert_eq!(
        window
            .global::<AdvancedSettingsState>()
            .get_focused_option_key(),
        0
    );
    clipboard(" screenshot-template = frame=%n ");
    control("v".into());
    assert_eq!(
        row(),
        MpvOption {
            name: "screenshot-template".into(),
            value: "frame=%n".into()
        }
    );
    assert_eq!(writes.get(), 1);
    assert_eq!(
        cell("Key").accessible_value().as_deref(),
        Some("screenshot-template")
    );

    control("a".into());
    press("draft".into());
    assert!(window.invoke_paste_advanced_option());
    update_timers_and_animations();
    assert_eq!(
        cell("Key").accessible_value().as_deref(),
        Some("screenshot-template")
    );
    assert_eq!(writes.get(), 1);

    click("Value");
    assert!(!window.invoke_paste_advanced_option());
    control("a".into());
    clipboard("literal=equals");
    control("v".into());
    assert_eq!(row().value, "frame=%n");
    click("Key");
    assert_eq!(row().value, "literal=equals");
    assert_eq!(writes.get(), 2);

    control("a".into());
    clipboard("screenshot-template");
    control("v".into());
    press("=literal".into());
    press(Key::Escape.into());
    click("Value");
    assert_eq!(row().name, "screenshot-template");
    assert_eq!(writes.get(), 2);
    window.hide()?;
    Ok(())
}

#[test]
fn option_editor_scrolls_and_persists_completed_moves_once() -> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let profile = riina_test_support::TempDir::new("advanced-option-order")?;
    let path = profile.path().join("preferences.json");
    let mut initial = Preferences::default();
    initial.advanced.enabled = true;
    initial.advanced.user_options = (0..64)
        .map(|index| MpvOption {
            name: "volume".into(),
            value: index.to_string(),
        })
        .collect();
    let window = PreferencesWindow::new()?;
    install_window(&window, &initial.advanced);
    let writer = Writer::new(path.clone(), initial.clone());
    writer.save(&initial)?;
    let weak = window.as_weak();
    let writes = Rc::new(Cell::new(0));
    let observed = writes.clone();
    window.on_settings_changed(move || {
        let mut saved = initial.clone();
        saved.advanced = current_window(&weak.upgrade().unwrap()).unwrap();
        writer.save(&saved).unwrap();
        observed.set(observed.get() + 1);
    });

    let view = window.window();
    view.set_size(LogicalSize::new(720.0, 550.0));
    window.show()?;
    window.set_selected_pane(8);
    window.set_advanced_scroll_position(-210.0);
    update_timers_and_animations();
    let strip = ElementHandle::find_by_element_id(&window, "AdvancedMpvOptionsEditor::drag-strip")
        .next()
        .ok_or("Missing drag strip")?;
    let origin = strip.absolute_position();
    let left = PointerEventButton::Left;
    let position = |offset| LogicalPosition::new(origin.x + 10.0, origin.y + offset);
    let start = position(10.0);
    let finish = position(65.0);
    let press = || {
        view.dispatch_event(WindowEvent::PointerPressed {
            position: start,
            button: left,
        })
    };
    let release = |position| {
        view.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: left,
        })
    };
    let key = |key| {
        let text = slint::SharedString::from(key);
        view.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        view.dispatch_event(WindowEvent::KeyReleased { text });
    };
    let options = || {
        window
            .global::<AdvancedSettingsState>()
            .get_advanced_mpv_options()
    };
    let values = || {
        options()
            .iter()
            .take(4)
            .map(|row| row.value.to_string())
            .collect::<Vec<_>>()
    };

    assert!(ElementHandle::find_by_accessible_label(&window, "Value").count() < 12);
    press();
    view.dispatch_event(WindowEvent::PointerMoved { position: finish });
    key(Key::Escape);
    release(finish);
    assert_eq!(writes.get(), 0);

    press();
    view.dispatch_event(WindowEvent::PointerMoved { position: finish });
    release(finish);
    assert_eq!(values(), ["1", "2", "0", "3"]);
    assert_eq!(writes.get(), 1);
    assert_eq!(
        window
            .global::<AdvancedSettingsState>()
            .get_advanced_mpv_option_selection(),
        2
    );
    let saved = crate::preference_load::read_valid(&path)?.unwrap();
    assert_eq!(saved.advanced.user_options[2].value, "0");
    window.invoke_advanced_option_moved(2, 3);
    window.invoke_advanced_option_moved(64, 0);
    assert_eq!(writes.get(), 1);

    view.dispatch_event(WindowEvent::KeyPressed {
        text: Key::Alt.into(),
    });
    key(Key::UpArrow);
    view.dispatch_event(WindowEvent::KeyReleased {
        text: Key::Alt.into(),
    });
    assert_eq!(values(), ["1", "0", "2", "3"]);
    assert_eq!(writes.get(), 2);

    view.dispatch_event(WindowEvent::PointerScrolled {
        position: LogicalPosition::new(origin.x - 60.0, origin.y + 36.0),
        delta_x: 0.0,
        delta_y: -2000.0,
    });
    mock_elapsed_time(500);
    update_timers_and_animations();
    assert!(
        ElementHandle::find_by_accessible_label(&window, "Value")
            .any(|row| row.accessible_value().as_deref() == Some("63"))
    );
    window.hide()?;
    Ok(())
}
