use super::*;
use riina_core::key_bindings::Settings;
use riina_ui::{PlaybackMenuCatalog, PlayerControlActions, PlayerMenuActions};
use slint::{
    ComponentHandle, Model, SharedString,
    platform::{Key, WindowEvent},
};
use std::{cell::RefCell, rc::Rc};

fn bindings(items: &[(&str, &str)]) -> Rc<Bindings> {
    Rc::new(Bindings::new(
        items
            .iter()
            .map(|&(key, action)| Mapping {
                key: key.into(),
                action: action.into(),
                kind: ActionKind::Mpv,
                comment: None,
            })
            .collect(),
    ))
}

#[test]
fn switching_profiles_replaces_playback_shortcuts_and_keeps_fixed_commands()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new()?;
    app.set_loaded(true);
    app.show()?;
    app.invoke_focus_player();
    let actions = app.global::<PlayerMenuActions>();
    let received = Rc::new(RefCell::new(Vec::new()));
    let record = |name| {
        let received = received.clone();
        move || received.borrow_mut().push(name)
    };
    actions.on_toggle_pause(record("pause"));
    actions.on_toggle_fullscreen(record("fullscreen"));
    actions.on_take_screenshot(record("screenshot"));
    actions.on_open_jump_time_dialog(record("jump"));
    let seek = received.clone();
    actions.on_seek_relative(move |_| seek.borrow_mut().push("seek"));

    let press = |text: SharedString| {
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    };
    let primary: SharedString = Key::Control.into();
    let chord = |letter: &str| {
        app.window().dispatch_event(WindowEvent::KeyPressed {
            text: primary.clone(),
        });
        press(letter.into());
        app.window().dispatch_event(WindowEvent::KeyReleased {
            text: primary.clone(),
        });
    };
    let custom = Settings {
        current_profile: "Focused Test".into(),
        ..Default::default()
    };

    crate::key_binding_preferences::install_bindings(
        &app,
        &custom,
        bindings(&[("k", "cycle pause"), ("Meta+g", "screenshot")]),
        Default::default(),
    );
    press("f".into());
    press(" ".into());
    press(Key::RightArrow.into());
    chord("s");
    assert!(received.borrow().is_empty());
    press("k".into());
    chord("g");
    chord("j");
    assert_eq!(received.take(), ["pause", "screenshot", "jump"]);

    crate::key_binding_preferences::install_player(&app, &Settings::default(), Default::default());
    press("k".into());
    chord("g");
    assert!(received.borrow().is_empty());
    press(" ".into());
    press("f".into());
    press(Key::RightArrow.into());
    chord("s");
    assert_eq!(
        received.take(),
        ["pause", "fullscreen", "seek", "screenshot"]
    );
    app.hide()?;
    Ok(())
}

#[test]
fn profile_menu_steps_show_and_dispatch_the_first_compatible_binding()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new()?;
    slint::select_bundled_translation("en")?;
    let profile = bindings(&[
        ("F1", "seek 90"),
        ("F2", "seek 10 absolute"),
        ("F3", "no-osd seek 10"),
        ("F4", "seek 12.5 relative+exact"),
        ("F5", "seek 15"),
        ("F6", "seek -9"),
        ("F7", "multiply speed 1.75"),
        ("F8", "multiply speed 1.25"),
        ("F9", "add volume 8"),
        ("F10", "add volume -2"),
    ]);
    crate::key_binding_preferences::install_bindings(
        &app,
        &Settings::default(),
        profile,
        Default::default(),
    );
    let model = app.get_menu_shortcuts();
    for (index, key, amount) in [
        (2, "F4", 12.5),
        (3, "F6", 9.0),
        (7, "F7", 1.75),
        (9, "F8", 1.25),
        (33, "F9", 8.0),
        (36, "F10", 2.0),
    ] {
        let row = model.row_data(index).ok_or("missing numeric menu row")?;
        assert_eq!(Some(row.shortcut), shortcut_keys(key));
        assert_eq!(
            row.amount.as_str(),
            crate::localized_number::format_up_to_six_decimals(amount)
        );
    }

    let catalog = PlaybackMenuCatalog::new()?;
    let families = catalog.snapshot(model);
    let step = crate::localized_number::format_up_to_six_decimals(12.5);
    let factor = crate::localized_number::format_up_to_six_decimals(1.75);
    assert!(
        families[0]
            .children
            .iter()
            .any(|row| row.title == format!("Step Forward {step}s"))
    );
    assert!(
        families[0]
            .children
            .iter()
            .any(|row| row.title == format!("Speed Up by {factor}x"))
    );
    let volume_amount = crate::localized_number::format_up_to_six_decimals(8.0);
    assert!(
        families[2]
            .children
            .iter()
            .any(|row| row.title == format!("Volume + {volume_amount}%"))
    );

    let actions = app.global::<PlayerMenuActions>();
    let raw = Rc::new(RefCell::new(Vec::<SharedString>::new()));
    let received = raw.clone();
    app.global::<PlayerControlActions>()
        .on_execute_mpv_input_action(move |action| received.borrow_mut().push(action));
    let volume = Rc::new(RefCell::new(Vec::new()));
    let received = volume.clone();
    actions.on_adjust_volume(move |delta| received.borrow_mut().push(delta));
    assert!(actions.invoke_profile_menu_step(2));
    assert!(actions.invoke_profile_menu_step(7));
    assert!(actions.invoke_profile_menu_step(33));
    assert!(actions.invoke_profile_menu_step(36));
    assert_eq!(
        raw.borrow().as_slice(),
        &["seek 12.5 relative+exact", "multiply speed 1.75"].map(SharedString::from)
    );
    assert_eq!(volume.borrow().as_slice(), &[8.0, -2.0]);

    crate::key_binding_preferences::install_bindings(
        &app,
        &Settings::default(),
        bindings(&[("F1", "seek 5")]),
        Default::default(),
    );
    assert!(!actions.invoke_profile_menu_step(2));
    assert!(!actions.invoke_profile_menu_step(33));
    let restored = catalog.snapshot(app.get_menu_shortcuts());
    assert!(
        restored[0]
            .children
            .iter()
            .any(|row| row.title == "Step Forward 5s")
    );
    assert!(
        restored[2]
            .children
            .iter()
            .any(|row| row.title == "Volume + 5%")
    );
    Ok(())
}
