use super::*;
use riina_ui::{MenuShortcutRow, PlayerMenuActions};
use slint::{
    LogicalSize, SharedString,
    platform::{Key, WindowEvent},
};
use std::cell::Cell;

#[test]
fn player_menu_measures_each_panel_and_keeps_cascades_in_the_viewport()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    app.show()?;
    let mut caption = PlaylistPopupRow {
        title: "Previous Chapter".into(),
        ..Default::default()
    };
    let plain_width = app.invoke_measure_playlist_popup_row(caption.clone());
    caption.shortcut = "Ctrl+Shift+<".into();
    assert!(app.invoke_measure_playlist_popup_row(caption) > plain_width + 40.0);
    let leaf = |title: &str, shortcut: &str| Entry::Item {
        title: title.into(),
        shortcut: shortcut.into(),
        enabled: true,
        checkable: false,
        checked: false,
        target: Target::Action(()),
    };
    let entries = || {
        vec![
            leaf("Stop and Clear Playlists", "Ctrl+."),
            Entry::Item {
                title: "Playlist".into(),
                shortcut: String::new(),
                enabled: true,
                checkable: false,
                checked: false,
                target: Target::Submenu(vec![leaf("sample-test-pattern.gif", "")]),
            },
            Entry::Item {
                title: "Rotation".into(),
                shortcut: String::new(),
                enabled: true,
                checkable: false,
                checked: false,
                target: Target::Submenu(vec![leaf("270°", "")]),
            },
        ]
    };
    let viewport = |width| PlaylistPopupBounds {
        x: 0.0,
        y: 40.0,
        width,
        height: 500.0,
    };
    let mut menu = Menu::new(
        &app,
        viewport(640.0),
        LogicalPosition::new(12.0, 40.0),
        entries(),
        true,
    );
    assert!(menu.point(0, 1, 68.0, false).is_none());
    let parent = &menu.layers[0].bounds;
    let child = &menu.layers[1].bounds;
    assert!(parent.width < PLAYER_MENU_MAX_WIDTH && parent.width > child.width);
    assert_eq!(child.x, parent.x + parent.width);
    let expected_child_width = child.width;
    assert!(menu.point(0, 2, 92.0, false).is_none());
    assert!(menu.layers[1].bounds.width < 100.0);

    let mut menu = Menu::new(
        &app,
        viewport(640.0),
        LogicalPosition::new(620.0, 40.0),
        entries(),
        true,
    );
    assert!(menu.point(0, 1, 68.0, false).is_none());
    assert_eq!(
        menu.layers[1].bounds.x + expected_child_width,
        menu.layers[0].bounds.x
    );

    let mut menu = Menu::new(
        &app,
        viewport(210.0),
        LogicalPosition::new(12.0, 40.0),
        entries(),
        true,
    );
    assert!(menu.point(0, 1, 68.0, false).is_none());
    assert_eq!(menu.layers.len(), 1);
    assert!(menu.point(0, 1, 68.0, true).is_none());
    let child = menu
        .panels
        .row_data(1)
        .ok_or("Missing compact child panel")?;
    assert!(child.back && child.bounds.x + child.bounds.width <= 210.0);
    assert!(child.bounds.width >= menu.layers[0].bounds.width);
    assert!(menu.handle(PlaylistPopupInput::Back, 1, 0, 0.0).is_none());
    assert_eq!(menu.layers.len(), 1);
    Ok(())
}

#[test]
fn jump_to_shortcut_reaches_the_player_with_the_client_menu_strip()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let app = super::super::player_bar::new_player()?;
    app.set_loaded(true);
    app.show()?;
    app.invoke_focus_player();
    let jumps = Rc::new(Cell::new(0));
    let observed = jumps.clone();
    app.global::<PlayerMenuActions>()
        .on_open_jump_time_dialog(move || observed.set(observed.get() + 1));
    let dispatch = |text: SharedString, down| {
        let event = if down {
            WindowEvent::KeyPressed { text }
        } else {
            WindowEvent::KeyReleased { text }
        };
        app.window().dispatch_event(event);
    };
    dispatch("j".into(), true);
    dispatch("j".into(), false);
    assert_eq!(jumps.get(), 0);

    for (index, profile) in ["IINA Default", "mpv Default"].into_iter().enumerate() {
        app.global::<riina_ui::PlayerPreferences>()
            .set_key_binding_current_profile(profile.into());
        dispatch(Key::Control.into(), true);
        dispatch("j".into(), true);
        dispatch("j".into(), false);
        dispatch(Key::Control.into(), false);
        assert_eq!(jumps.get(), index + 1);
    }
    app.hide()?;
    Ok(())
}

#[test]
fn keyboard_crosses_nested_playlist_menus_and_skips_headings_and_disabled_items()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    app.window().set_size(LogicalSize::new(390.0, 390.0));
    app.set_loaded(true);
    let mut shortcuts = vec![MenuShortcutRow::default(); 4];
    for (index, key) in [(2, "RightArrow"), (3, "LeftArrow")] {
        shortcuts[index].shortcut = slint::Keys::from_parts([key])?;
    }
    app.set_menu_shortcuts(ModelRc::new(VecModel::from(shortcuts)));
    let seeks = Rc::new(Cell::new(0));
    let recorded = seeks.clone();
    app.global::<PlayerMenuActions>()
        .on_seek_relative(move |_| recorded.set(recorded.get() + 1));
    app.show()?;
    slint::platform::update_timers_and_animations();
    let leaf = |title: &str, enabled, action| Entry::Item {
        title: title.into(),
        shortcut: String::new(),
        enabled,
        checkable: enabled,
        checked: enabled,
        target: Target::Action(action),
    };
    let entries = vec![
        Entry::Heading("Playback".into()),
        leaf("Disabled", false, 0),
        Entry::Separator,
        Entry::Item {
            title: "Tools".into(),
            shortcut: String::new(),
            enabled: true,
            checkable: false,
            checked: false,
            target: Target::Submenu(vec![leaf("Select", true, 1)]),
        },
    ];
    let action = Rc::new(Cell::new(None));
    let selected = action.clone();
    show(
        &app,
        LogicalPosition::new(388.0, 383.0),
        "Playlist menu",
        entries,
        move |item| {
            selected.set(Some(item));
        },
    );
    let popup = app.global::<PlaylistPluginPopupState>();
    let key = |key: Key| {
        let text: SharedString = key.into();
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
        slint::platform::update_timers_and_animations();
    };
    slint::platform::update_timers_and_animations();
    assert!(popup.get_shown());
    let root = popup.get_panels().row_data(0).ok_or("Missing root menu")?;
    assert!(root.bounds.x + root.bounds.width <= 390.0);
    assert!(root.bounds.y + root.bounds.height <= 390.0);
    let heading = root.rows.row_data(0).ok_or("Missing section heading")?;
    assert!(heading.heading);
    assert!(!heading.enabled);

    key(Key::DownArrow);
    key(Key::RightArrow);
    assert_eq!(popup.get_panels().row_count(), 2);
    key(Key::LeftArrow);
    assert_eq!(popup.get_panels().row_count(), 1);
    key(Key::RightArrow);
    key(Key::Return);
    assert_eq!(action.get(), Some(1));
    assert!(!popup.get_shown());
    assert_eq!(seeks.get(), 0);
    key(Key::RightArrow);
    assert_eq!(seeks.get(), 1);
    app.hide()?;
    Ok(())
}
