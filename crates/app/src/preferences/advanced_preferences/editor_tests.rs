use super::{current_window, install_window};
use crate::{AdvancedSettingsState, PreferencesWindow, preference_store::Writer};
use i_slint_backend_testing::{ElementHandle, testing_backend::mock_elapsed_time};
use riina_core::{Preferences, advanced_preferences::MpvOption};
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize, Model,
    platform::{Key, PointerEventButton, WindowEvent, update_timers_and_animations},
};
use std::{cell::Cell, error::Error, rc::Rc};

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
