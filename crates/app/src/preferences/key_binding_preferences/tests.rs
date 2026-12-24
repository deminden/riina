use super::bindings::Bindings;
#[cfg(not(target_os = "macos"))]
use super::builtins::BUILTIN_PROFILES;
use super::*;
use super::{
    action_names::ActionNames,
    builtins::{SYSTEM_MEDIA_ROWS, builtin_mappings},
    dispatch::{RuntimeAction, install_dispatch, is_system_media_key, runtime_action},
    editor::{display_row, matches_query, visible_source_indices},
    keys::normalize_profile_key,
    menus::{MENU_SHORTCUT_ACTIONS, menu_shortcut_rows},
};
use crate::platform::system_media_session::key_actions::preferred_system_skip_interval;
use riina_core::key_bindings::{ActionKind, Mapping};

struct EnglishNames;

impl ActionNames for EnglishNames {
    fn name(&self, action: riina_ui::KeyAction, _: &str) -> slint::SharedString {
        match action {
            riina_ui::KeyAction::VideoPanel => "Video panel".into(),
            riina_ui::KeyAction::CycleAudioTrack => "Cycle audio track".into(),
            other => format!("{other:?}").into(),
        }
    }
}

fn shortcut(mac: &str, windows: &str) -> String {
    if crate::platform::capabilities().primary_shortcut_is_meta {
        mac.to_owned()
    } else {
        windows.to_owned()
    }
}

#[test]
fn encoded_slint_keys_record_portable_profile_names() {
    use slint::platform::Key;
    for (key, name) in [
        (Key::LeftArrow, "LEFT"),
        (Key::RightArrow, "RIGHT"),
        (Key::UpArrow, "UP"),
        (Key::DownArrow, "DOWN"),
        (Key::Return, "ENTER"),
        (Key::Escape, "ESC"),
        (Key::Tab, "TAB"),
        (Key::Backspace, "BS"),
        (Key::Delete, "DEL"),
        (Key::Insert, "INS"),
        (Key::Home, "HOME"),
        (Key::End, "END"),
        (Key::PageUp, "PGUP"),
        (Key::PageDown, "PGDWN"),
        (Key::F1, "F1"),
        (Key::F12, "F12"),
        (Key::F24, "F24"),
    ] {
        let text = slint::SharedString::from(key);
        let recorded = slint_recorded_key(
            text.as_str(),
            Modifiers {
                control: true,
                ..Modifiers::NONE
            },
        )
        .unwrap();
        let primary = shortcut("Meta", "Ctrl");
        assert_eq!(recorded, format!("{primary}+{name}"));
        assert_eq!(normalize_profile_key(&recorded), recorded);
        let mapping = Mapping {
            key: recorded,
            action: "cycle pause".into(),
            kind: ActionKind::Mpv,
            comment: None,
        };
        let serialized =
            riina_core::key_bindings::serialize(std::slice::from_ref(&mapping)).unwrap();
        assert_eq!(
            riina_core::key_bindings::parse(&serialized).unwrap(),
            [mapping]
        );
    }
}

#[test]
fn encoded_modifier_keys_are_not_recorded_as_shortcuts() {
    use slint::platform::Key;
    for key in [
        Key::Control,
        Key::ControlR,
        Key::Shift,
        Key::ShiftR,
        Key::Alt,
        Key::AltGr,
        Key::Meta,
        Key::MetaR,
    ] {
        assert_eq!(
            recorded_key(
                slint::SharedString::from(key).as_str(),
                Modifiers {
                    control: true,
                    ..Modifiers::NONE
                }
            ),
            None
        );
    }
}

#[test]
fn menus_do_not_install_accelerators_for_shadowed_profile_keys() {
    let mappings = [
        ("SPACE", "cycle pause"),
        ("space", "stop"),
        ("p", "cycle pause"),
    ]
    .map(|(key, action)| Mapping {
        key: key.into(),
        action: action.into(),
        kind: ActionKind::Mpv,
        comment: None,
    });
    let rows = menu_shortcut_rows(&Bindings::new(mappings.to_vec()));
    assert_eq!(rows[0].shortcut, shortcut_keys("p").unwrap());
    assert_eq!(rows[1].shortcut, shortcut_keys("SPACE").unwrap());
}

#[test]
fn captured_iina_defaults_begin_with_the_panel_and_track_actions() {
    let mappings = builtin_mappings("IINA Default");
    let visible: Vec<_> = mappings
        .iter()
        .take(7)
        .map(|mapping| (mapping.key.as_str(), mapping.action.as_str(), mapping.kind))
        .collect();
    assert_eq!(
        visible,
        [
            ("Shift+Meta+v", "video-panel", ActionKind::Riina),
            ("Shift+Meta+a", "audio-panel", ActionKind::Riina),
            ("Shift+Meta+s", "sub-panel", ActionKind::Riina),
            ("Ctrl+Meta+v", "cycle video", ActionKind::Mpv),
            ("Ctrl+Meta+s", "cycle sub", ActionKind::Mpv),
            ("Ctrl+Meta+a", "cycle audio", ActionKind::Mpv),
            ("SPACE", "cycle pause", ActionKind::Mpv),
        ]
    );
}

#[test]
fn iina_default_profile_includes_keyboard_and_media_mute_shortcuts() {
    let mappings = builtin_mappings("IINA Default");
    let mute_keys: Vec<_> = mappings
        .iter()
        .filter(|mapping| mapping.action == "cycle mute")
        .map(|mapping| mapping.key.as_str())
        .collect();

    assert_eq!(mute_keys, ["Meta+/", "m", "MUTE"]);
    assert_eq!(
        normalize_profile_key("Meta+/"),
        if crate::platform::capabilities().primary_shortcut_is_meta {
            "Meta+/"
        } else {
            "Ctrl+/"
        }
    );
    let displayed = display_row(
        &EnglishNames,
        mappings
            .iter()
            .find(|mapping| mapping.key == "Meta+/")
            .unwrap(),
        false,
    );
    assert_eq!(displayed.key.as_str(), shortcut("⌘/", "Ctrl+/"));
}

#[test]
fn settings_shortcuts_show_platform_modifiers_and_preserve_raw_bindings() {
    for (key, mac, other) in [
        ("Shift+Meta+v", "⇧⌘V", "Ctrl+Shift+V"),
        ("Ctrl+Meta+v", "⌃⌘V", "Ctrl+Alt+V"),
        ("Meta+.", "⌘.", "Ctrl+."),
        ("Meta+D", "⇧⌘D", "Ctrl+Shift+D"),
    ] {
        let mapping = Mapping {
            key: key.into(),
            action: "cycle pause".into(),
            kind: ActionKind::Mpv,
            comment: None,
        };
        assert_eq!(
            display_row(&EnglishNames, &mapping, false).key.as_str(),
            shortcut(mac, other)
        );
        assert_eq!(display_row(&EnglishNames, &mapping, true).key.as_str(), key);
        assert_eq!(mapping.key, key);
    }
}

#[test]
#[cfg(not(target_os = "macos"))]
fn settings_shortcuts_use_the_menu_formatter_for_each_builtin_profile() {
    for profile in BUILTIN_PROFILES {
        for mapping in builtin_mappings(profile) {
            let row = display_row(&EnglishNames, &mapping, false);
            assert!(!row.key.is_empty(), "{profile}: {}", mapping.key);
            if let Some(keys) = shortcut_keys(&mapping.key) {
                assert_eq!(
                    row.key.as_str(),
                    keys.to_string(),
                    "{profile}: {}",
                    mapping.key
                );
            }
            assert_eq!(
                display_row(&EnglishNames, &mapping, true).key.as_str(),
                mapping.key
            );
        }
    }
}

#[test]
fn iina_default_profile_routes_online_subtitle_search() {
    let mappings = builtin_mappings("IINA Default");
    let mapping = mappings
        .iter()
        .find(|mapping| mapping.action == "find-online-subs")
        .unwrap();

    assert_eq!(mapping.key, "Meta+D");
    assert_eq!(mapping.kind, ActionKind::Riina);
    assert!(matches!(
        runtime_action(mapping),
        Some(RuntimeAction::FindOnlineSubs)
    ));
    assert_eq!(
        normalize_profile_key(&mapping.key),
        if crate::platform::capabilities().primary_shortcut_is_meta {
            "Shift+Meta+d"
        } else {
            "Ctrl+Shift+d"
        }
    );
    assert_eq!(
        display_row(&EnglishNames, mapping, false).key.as_str(),
        shortcut("⇧⌘D", "Ctrl+Shift+D")
    );
}

#[test]
fn iina_default_profile_covers_primary_source_mappings() {
    let mappings = builtin_mappings("IINA Default");
    let source_mappings = [
        ("Alt+RIGHT", "frame-step"),
        ("Alt+LEFT", "frame-back-step"),
        ("Shift+LEFT", "sub-seek -1"),
        ("Shift+RIGHT", "sub-seek 1"),
        ("Meta+L", "cycle-values loop \"inf\" \"no\""),
        ("Shift+_", "set audio-delay 0"),
        ("Z", "add sub-delay -0.5"),
        ("X", "add sub-delay 0.5"),
        ("Alt+Z", "add sub-delay -0.1"),
        ("Alt+X", "add sub-delay 0.1"),
        ("C", "set sub-delay 0"),
        ("ESC", "set fullscreen no"),
        ("ENTER", "set fullscreen yes"),
    ];

    for (key, action) in source_mappings {
        let mapping = mappings
            .iter()
            .find(|mapping| mapping.key == key && mapping.action == action)
            .unwrap_or_else(|| panic!("missing IINA default mapping {key} {action}"));
        assert!(
            runtime_action(mapping).is_some(),
            "IINA default action has no runtime route: {key} {action}"
        );
    }
}

#[test]
fn iina_alternative_bindings_route_supported_player_actions() {
    let mappings = builtin_mappings("IINA Default");
    let alternatives = [
        ("q", "quit"),
        ("p", "cycle pause"),
        ("o", "show-progress"),
        ("P", "show-progress"),
        ("Shift+PGUP", "seek 600"),
        ("Shift+PGDWN", "seek -600"),
        ("G", "add sub-scale +0.1"),
        ("F", "add sub-scale -0.1"),
        ("Alt+v", "cycle secondary-sub-visibility"),
        ("E", "cycle edition"),
    ];

    for (key, action) in alternatives {
        let mapping = mappings
            .iter()
            .find(|mapping| mapping.key == key && mapping.action == action)
            .unwrap_or_else(|| panic!("missing alternative mapping {key} {action}"));
        assert!(
            runtime_action(mapping).is_some(),
            "alternative mapping has no runtime route: {key} {action}"
        );
    }
    assert!(is_system_media_key("POWER"));
    assert!(is_system_media_key("CLOSE_WIN"));
}

#[test]
fn every_iina_default_and_system_key_has_a_runtime_route() {
    let mut mappings = builtin_mappings("IINA Default");
    mappings.extend(SYSTEM_MEDIA_ROWS.iter().map(|(key, action)| Mapping {
        key: (*key).into(),
        action: (*action).into(),
        kind: ActionKind::Mpv,
        comment: None,
    }));

    for mapping in mappings {
        assert!(
            runtime_action(&mapping).is_some(),
            "IINA default key has no runtime route: {} {}",
            mapping.key,
            mapping.action
        );
    }
}

#[test]
fn key_binding_search_matches_visible_and_raw_values_case_insensitively() {
    let mapping = &builtin_mappings("IINA Default")[0];
    assert!(matches_query(&EnglishNames, mapping, false, "video panel"));
    assert!(matches_query(&EnglishNames, mapping, true, "meta+v"));
    assert!(!matches_query(&EnglishNames, mapping, false, "subtitle"));
}

#[test]
fn filtered_rows_keep_their_source_mapping_identity() {
    let mappings = [
        ("Ctrl+k", "cycle pause", ActionKind::Mpv),
        ("Meta+s", "screenshot", ActionKind::Mpv),
        ("Ctrl+Meta+a", "cycle audio", ActionKind::Mpv),
        ("Shift+Meta+s", "sub-panel", ActionKind::Riina),
    ]
    .map(|(key, action, kind)| Mapping {
        key: key.into(),
        action: action.into(),
        kind,
        comment: None,
    });
    assert_eq!(
        visible_source_indices(&EnglishNames, &mappings, false, "cycle audio"),
        [2]
    );
    assert_eq!(
        visible_source_indices(&EnglishNames, &mappings, true, "META+S"),
        [1, 3]
    );
    assert_eq!(
        visible_source_indices(&EnglishNames, &mappings, false, "missing"),
        Vec::<usize>::new()
    );
}

#[test]
fn recorded_shortcuts_use_mpv_names_and_preserve_modifier_order() {
    assert_eq!(recorded_key(" ", Modifiers::NONE).as_deref(), Some("SPACE"));
    assert_eq!(
        recorded_key(
            "ArrowLeft",
            Modifiers {
                control: true,
                shift: true,
                ..Modifiers::NONE
            }
        )
        .as_deref(),
        Some("Ctrl+Shift+LEFT")
    );
    assert_eq!(
        recorded_key(
            "V",
            Modifiers {
                shift: true,
                meta: true,
                ..Modifiers::NONE
            }
        )
        .as_deref(),
        Some("Shift+Meta+v")
    );
    assert_eq!(
        recorded_key(
            "Control",
            Modifiers {
                control: true,
                ..Modifiers::NONE
            }
        ),
        None
    );
}

#[test]
fn recorded_profile_keys_match_platform_primary_shortcuts() {
    let video_panel = normalize_profile_key("Shift+Meta+v");
    if crate::platform::capabilities().primary_shortcut_is_meta {
        assert_eq!(video_panel, "Shift+Meta+v");
    } else {
        assert_eq!(video_panel, "Ctrl+Shift+v");
        assert_eq!(normalize_profile_key("Ctrl+Meta+v"), "Ctrl+Alt+v");
    }
    assert_eq!(normalize_profile_key("R"), "Shift+r");
    assert_eq!(normalize_profile_key("SPACE"), "SPACE");
    assert_eq!(normalize_profile_key("RIGHT"), "RIGHT");
}

#[test]
fn menu_shortcuts_follow_the_active_profile_for_both_player_surfaces() {
    let mappings = builtin_mappings("IINA Default");
    let rows = menu_shortcut_rows(&Bindings::new(mappings.to_vec()));
    assert_eq!(rows.len(), MENU_SHORTCUT_ACTIONS.len());
    assert_eq!(
        rows[0].shortcut.to_string(),
        slint::Keys::from_parts(["Space"]).unwrap().to_string()
    );
    let video_panel_key = slint::Keys::from_parts(["Control", "Shift", "v"]).unwrap();
    assert_eq!(rows[18].shortcut, video_panel_key);
    let cycle_video_key = if crate::platform::capabilities().primary_shortcut_is_meta {
        slint::Keys::from_parts(["Control", "Meta", "v"]).unwrap()
    } else {
        slint::Keys::from_parts(["Control", "Alt", "v"]).unwrap()
    };
    assert_eq!(rows[19].shortcut, cycle_video_key);
    let ab_loop_key = slint::Keys::from_parts(["Control", "l"]).unwrap();
    assert_eq!(rows[46].shortcut, ab_loop_key);
    let mpv_rows = menu_shortcut_rows(&Bindings::new(builtin_mappings("mpv Default")));
    assert_eq!(
        mpv_rows[46].shortcut,
        slint::Keys::from_parts(["l"]).unwrap()
    );
    let custom = Mapping {
        key: "Ctrl+k".into(),
        action: "cycle pause".into(),
        kind: ActionKind::Mpv,
        comment: None,
    };
    let custom_rows = menu_shortcut_rows(&Bindings::new(vec![custom]));
    assert_eq!(
        custom_rows[0].shortcut,
        slint::Keys::from_parts([shortcut("Meta", "Control").as_str(), "k"]).unwrap()
    );
    assert!(custom_rows[18].shortcut.to_string().is_empty());
    assert!(custom_rows[46].shortcut.to_string().is_empty());
    let plugin_shortcut = shortcut_keys("Cmd+t").unwrap();
    let plugin_expected = slint::Keys::from_parts(["Control", "t"]).unwrap();
    assert_eq!(plugin_shortcut, plugin_expected);
}

#[test]
fn default_menu_hints_cover_bound_actions_and_prefer_primary_aliases() {
    let rows = menu_shortcut_rows(&Bindings::new(builtin_mappings("IINA Default")));
    for (index, (_, action)) in MENU_SHORTCUT_ACTIONS[..57].iter().enumerate() {
        if index != 45 {
            assert!(
                !rows[index].shortcut.to_string().is_empty(),
                "Missing hint: {action}"
            );
        }
    }
    assert!(
        rows[57..]
            .iter()
            .all(|row| row.shortcut.to_string().is_empty())
    );
    let primary = "Control";
    let secondary = shortcut("Meta", "Alt");
    assert_eq!(
        rows[27].shortcut,
        slint::Keys::from_parts([primary, secondary.as_str(), "f"]).unwrap()
    );
    assert_eq!(
        rows[37].shortcut,
        slint::Keys::from_parts([primary, "Slash"]).unwrap()
    );
    assert_eq!(
        rows[47].shortcut,
        slint::Keys::from_parts([primary, "Shift", "l"]).unwrap()
    );
}

#[test]
fn shifted_punctuation_and_literal_plus_survive_profile_and_menu_conversion() {
    for punctuation in [
        "<", ">", "(", ")", "_", "+", "[", "]", "-", "=", "/", ",", ".", "`", "\\",
    ] {
        let key = format!("Ctrl+Shift+{punctuation}");
        assert_eq!(normalize_profile_key(&key), key);
        assert_eq!(
            shortcut_keys(&key).unwrap(),
            slint::Keys::from_parts([shortcut("Meta", "Control").as_str(), "Shift", punctuation])
                .unwrap(),
            "{key}",
        );
    }
    for key in ["+", "Ctrl++", "Ctrl+Alt++", "Ctrl+Shift++"] {
        assert_eq!(normalize_profile_key(key), key);
        assert!(shortcut_keys(key).is_some(), "{key}");
    }
    assert_eq!(
        recorded_key(
            "+",
            Modifiers {
                control: true,
                shift: true,
                ..Modifiers::NONE
            }
        )
        .as_deref(),
        Some("Ctrl+Shift++")
    );
    assert!(shortcut_keys("Ctrl+").is_none());
}

#[test]
fn runtime_dispatch_accepts_supported_actions_and_rejects_unbounded_commands() {
    let mapping = |action: &str, kind| Mapping {
        key: "SPACE".into(),
        action: action.into(),
        kind,
        comment: None,
    };
    assert!(matches!(
        runtime_action(&mapping("cycle pause", ActionKind::Mpv)),
        Some(RuntimeAction::TogglePause)
    ));
    assert!(matches!(
        runtime_action(&mapping("video-panel", ActionKind::Riina)),
        Some(RuntimeAction::SettingsPane(6))
    ));
    assert!(matches!(
        runtime_action(&mapping("fit-to-screen", ActionKind::Riina)),
        Some(RuntimeAction::FitToScreen)
    ));
    assert!(matches!(
        runtime_action(&mapping("find-online-subs", ActionKind::Riina)),
        Some(RuntimeAction::FindOnlineSubs)
    ));
    assert!(matches!(
        runtime_action(&mapping("bigger-window", ActionKind::Riina)),
        Some(RuntimeAction::ResizeWindow(4))
    ));
    assert!(matches!(
        runtime_action(&mapping("set window-scale 0.5", ActionKind::Mpv)),
        Some(RuntimeAction::ResizeWindow(0))
    ));
    for (action, direction) in [("add chapter 1", 1), ("add chapter -1", -1)] {
        assert!(matches!(
            runtime_action(&mapping(action, ActionKind::Mpv)),
            Some(RuntimeAction::AdjustChapter(step)) if step == direction
        ));
    }
    let prefixed = "no-osd add chapter 1";
    assert!(matches!(
        runtime_action(&mapping(prefixed, ActionKind::Mpv)),
        Some(RuntimeAction::MpvInputAction(action)) if action == prefixed
    ));
    assert!(runtime_action(&mapping("run calc.exe", ActionKind::Mpv)).is_none());
    assert!(runtime_action(&mapping("seek NaN", ActionKind::Mpv)).is_none());
}

#[test]
fn system_skip_intervals_follow_only_supported_seek_bindings() {
    let mapping = |action: &str, kind| Mapping {
        key: "FORWARD".into(),
        action: action.into(),
        kind,
        comment: None,
    };
    assert_eq!(preferred_system_skip_interval(None), Some(15.0));
    assert_eq!(
        preferred_system_skip_interval(Some(&mapping("seek -7 exact", ActionKind::Mpv))),
        Some(7.0)
    );
    assert_eq!(
        preferred_system_skip_interval(Some(&mapping("seek 7 absolute", ActionKind::Mpv))),
        None
    );
    assert_eq!(
        preferred_system_skip_interval(Some(&mapping("next", ActionKind::Riina))),
        None
    );
    assert_eq!(
        preferred_system_skip_interval(Some(&mapping("seek NaN", ActionKind::Mpv))),
        None
    );
}

#[test]
fn installed_profiles_dispatch_encoded_events_without_ui_fallbacks() {
    use slint::ComponentHandle;
    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new().unwrap();
    let position = std::rc::Rc::new(std::cell::Cell::new(0.0_f32));
    let observed = position.clone();
    app.menu_actions()
        .on_seek_relative(move |amount| observed.set(amount));
    let weak = app.as_weak();
    app.menu_actions().on_toggle_fullscreen(move || {
        if let Some(app) = weak.upgrade() {
            app.set_fullscreen(!app.get_fullscreen());
        }
    });
    install_player(
        &app,
        &riina_core::key_bindings::Settings::default(),
        crate::PlaybackStore::default(),
    );
    for (key, expected) in [
        (slint::platform::Key::LeftArrow, -5.0),
        (slint::platform::Key::RightArrow, 5.0),
    ] {
        assert!(app.control_actions().invoke_dispatch_key_binding(
            key.into(),
            false,
            false,
            false,
            false,
            false
        ));
        assert_eq!(position.get(), expected);
    }
    assert!(app.control_actions().invoke_dispatch_key_binding(
        slint::platform::Key::Return.into(),
        false,
        false,
        false,
        false,
        false,
    ));
    assert!(app.get_fullscreen());
    assert!(app.control_actions().invoke_dispatch_key_binding(
        slint::platform::Key::Escape.into(),
        false,
        false,
        false,
        false,
        false,
    ));
    assert!(!app.get_fullscreen());
}

#[test]
fn builtin_presets_keep_explicit_rows_media_actions_and_duplicate_precedence() {
    for (name, count, unique) in [
        ("IINA Default", 91, 91),
        ("mpv Default", 134, 134),
        ("VLC Default", 66, 66),
        ("Movist Default", 79, 76),
        ("Movist v2 Default", 81, 81),
    ] {
        let rows = builtin_mappings(name);
        assert_eq!(rows.len(), count, "{name}");
        assert_eq!(
            riina_core::key_bindings::parse(&riina_core::key_bindings::serialize(&rows).unwrap())
                .unwrap(),
            rows
        );
        assert!(rows.iter().all(|row| runtime_action(row).is_some()));
        let runtime = Bindings::new(mappings_for(name).unwrap());
        assert_eq!(runtime.effective().count(), unique, "{name}");
        let iina = name == "IINA Default";
        assert_eq!(
            runtime.get("STOP").unwrap().action,
            if iina { "stop" } else { "quit" }
        );
        for (key, interval) in [("FORWARD", 1.0), ("REWIND", -1.0)] {
            let expected = if iina { 15.0 } else { 60.0 };
            assert!(matches!(runtime_action(runtime.get(key).unwrap()),
                Some(RuntimeAction::Seek(seconds)) if seconds == interval * expected));
        }
    }

    let movist = Bindings::new(mappings_for("Movist Default").unwrap());
    for (key, action) in [
        ("Meta++", "multiply window-scale 1.1"),
        ("Meta+-", "multiply window-scale 0.9"),
    ] {
        assert_eq!(
            movist.get(&normalize_profile_key(key)).unwrap().action,
            action
        );
    }
    let vlc = Bindings::new(mappings_for("VLC Default").unwrap());
    let short = shortcut("Ctrl+Meta+LEFT", "Alt+LEFT");
    for (key, action) in [
        (short.as_str(), "seek -3"),
        ("Alt+Meta+LEFT", "seek -10"),
        ("Meta+LEFT", "playlist-prev"),
    ] {
        assert_eq!(vlc.get(&normalize_profile_key(key)).unwrap().action, action);
    }
    let mpv = Bindings::new(builtin_mappings("mpv Default"));
    let menu = menu_shortcut_rows(&mpv);
    assert_eq!(menu[21].shortcut, shortcut_keys("Alt+1").unwrap());
    assert_eq!(menu[47].shortcut, shortcut_keys("L").unwrap());
    assert_eq!(mpv.get("ENTER").unwrap().action, "playlist-next");
}

#[test]
fn alternate_preset_events_resize_float_and_quit_through_player_owners() {
    use std::{cell::RefCell, rc::Rc};

    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new().unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    let resize = events.clone();
    app.on_profile_window_scale_requested(move |action| resize.borrow_mut().push(action));
    let execute = events.clone();
    let controls = app.control_actions();
    controls.on_execute_mpv_input_action(move |action| execute.borrow_mut().push(action));
    let quit = events.clone();
    app.menu_actions()
        .on_quit_riina(move || quit.borrow_mut().push("quit".into()));

    let install_preset = |name: &str| {
        let settings = riina_core::key_bindings::Settings {
            current_profile: name.into(),
            ..Default::default()
        };
        install_player(&app, &settings, crate::PlaybackStore::default());
    };
    install_preset("VLC Default");
    assert!(controls.invoke_dispatch_key_binding("z".into(), false, false, false, false, false));
    assert!(controls.invoke_dispatch_key_binding("Z".into(), false, false, true, false, false));
    install_preset("Movist Default");
    assert!(controls.invoke_dispatch_key_binding("+".into(), true, false, true, false, false));
    install_preset("mpv Default");
    assert!(controls.invoke_dispatch_key_binding("T".into(), false, false, true, false, false));
    assert!(app.layout_state().get_window_on_top());
    assert!(controls.invoke_dispatch_key_binding("Q".into(), false, false, true, false, false));
    assert_eq!(
        *events.borrow(),
        [
            "cycle-values window-scale 0.25 0.5 1 2",
            "cycle-values window-scale 2 1 0.5 0.25",
            "multiply window-scale 1.1",
            "write-watch-later-config",
            "quit",
        ]
    );
}

#[test]
fn mapping_editor_records_a_key_and_builds_a_media_shortcut_without_replacing_raw_drafts() {
    use slint::{
        ComponentHandle, LogicalSize, SharedString,
        platform::{Key, WindowEvent},
    };
    use std::{cell::RefCell, rc::Rc};

    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new().unwrap();
    window.set_selected_pane(7);
    window.window().set_size(LogicalSize::new(750.0, 670.0));
    let form = window.key_binding_settings();
    form.on_build_binding_action(|command, selection, modifier, value| {
        riina_core::key_bindings::build_action(&command, &selection, &modifier, &value)
            .unwrap_or_default()
            .into()
    });
    let weak = window.as_weak();
    window.on_key_binding_key_recorded(move |key, control, alt, shift, meta| {
        let window = weak.upgrade().unwrap();
        if let Some(key) = slint_recorded_key(
            &key,
            Modifiers {
                control,
                alt,
                shift,
                meta,
            },
        ) {
            window
                .key_binding_settings()
                .set_key_binding_editor_key(key.into());
        }
    });
    let submitted = Rc::new(RefCell::new(None));
    let received = submitted.clone();
    window.on_key_binding_mapping_submitted(move |key, action, note, kind, row| {
        received.replace(Some((
            key.to_string(),
            action.to_string(),
            note.to_string(),
            kind,
            row,
        )));
    });
    let weak = window.as_weak();
    window.on_key_binding_editor_cancelled(move || {
        weak.upgrade()
            .unwrap()
            .key_binding_settings()
            .set_key_binding_editor_open(false);
    });
    window.show().unwrap();
    form.set_key_binding_editor_action("no-osd cycle pause".into());
    form.set_key_binding_editor_comment("keep this note".into());
    form.set_key_binding_editor_open(true);

    let press = |text: SharedString| {
        window
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        window
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    };
    press(Key::F6.into());
    assert_eq!(form.get_key_binding_editor_key().as_str(), "F6");
    press(Key::Backtab.into());
    press(Key::Tab.into());
    press(Key::F7.into());
    assert_eq!(form.get_key_binding_editor_key().as_str(), "F7");
    assert_eq!(
        form.get_key_binding_editor_action().as_str(),
        "no-osd cycle pause"
    );
    press(Key::Tab.into());
    press(Key::DownArrow.into());
    assert_eq!(form.get_key_binding_editor_key().as_str(), "PLAY");
    press(Key::Tab.into());
    press(Key::DownArrow.into());
    assert_eq!(form.get_key_binding_editor_action().as_str(), "open-file");
    assert_eq!(form.get_key_binding_editor_kind(), 1);
    press(Key::Tab.into());
    press(Key::DownArrow.into());
    assert_eq!(form.get_key_binding_editor_action().as_str(), "open-url");
    press(Key::Tab.into());
    press(Key::Return.into());
    assert_eq!(
        *submitted.borrow(),
        Some((
            "PLAY".into(),
            "open-url".into(),
            "keep this note".into(),
            1,
            -1
        ))
    );
    press(Key::Escape.into());
    assert!(!form.get_key_binding_editor_open());
    window.hide().unwrap();
}

#[test]
fn custom_application_bindings_dispatch_through_player_actions_and_ignore_held_deletion_keys() {
    use std::{cell::RefCell, rc::Rc};

    i_slint_backend_testing::init_no_event_loop();
    let app = crate::PlayerWindow::new().unwrap();
    let menu = app.menu_actions();
    let actions = Rc::new(RefCell::new(Vec::new()));
    macro_rules! record_actions {
        ($($callback:ident => $event:literal),+ $(,)?) => {
            $(
                let recorded = actions.clone();
                menu.$callback(move || recorded.borrow_mut().push($event));
            )+
        };
    }
    record_actions!(
        on_open_file => "open file",
        on_open_url_dialog => "open URL",
        on_save_current_playlist => "save playlist",
        on_save_downloaded_subtitle => "save subtitle",
        on_reveal_current_media => "reveal",
        on_delete_current_media => "trash",
        on_delete_current_media_permanently => "delete",
    );
    let reflections = actions.clone();
    menu.on_toggle_video_reflection(move |horizontal| {
        reflections
            .borrow_mut()
            .push(if horizontal { "mirror" } else { "flip" });
    });
    let bindings = [
        ("a", "open-file"),
        ("b", "open-url"),
        ("c", "save-playlist"),
        ("d", "save-downloaded-sub"),
        ("e", "show-current-file-in-finder"),
        ("f", "delete-current-file"),
        ("g", "delete-current-file-hard"),
        ("h", "toggle-mirror"),
        ("i", "toggle-flip"),
    ]
    .map(|(key, action)| Mapping {
        key: key.into(),
        action: action.into(),
        kind: ActionKind::Riina,
        comment: None,
    });
    let mappings = riina_core::key_bindings::serialize(&bindings).unwrap();
    let bindings = Bindings::new(riina_core::key_bindings::parse(&mappings).unwrap());
    let shortcuts = menu_shortcut_rows(&bindings);
    for (index, key) in (56..=60).zip(["e", "c", "h", "i", "d"]) {
        assert_eq!(shortcuts[index].shortcut, shortcut_keys(key).unwrap());
    }
    install_dispatch(&app, Rc::new(bindings), crate::PlaybackStore::default());
    let controls = app.control_actions();
    for key in ["a", "b", "c", "d", "e", "f", "g", "h", "i"] {
        assert!(controls.invoke_dispatch_key_binding(
            key.into(),
            false,
            false,
            false,
            false,
            false
        ));
    }
    for key in ["f", "g"] {
        assert!(controls.invoke_dispatch_key_binding(key.into(), false, false, false, false, true));
    }
    assert_eq!(
        *actions.borrow(),
        [
            "open file",
            "open URL",
            "save playlist",
            "save subtitle",
            "reveal",
            "trash",
            "delete",
            "mirror",
            "flip"
        ]
    );
}

#[test]
fn desktop_playlist_steps_intercept_only_custom_profile_actions() -> Result<(), slint::PlatformError>
{
    use std::{cell::RefCell, rc::Rc};

    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let calls = Rc::new(RefCell::new(Vec::new()));
    let recorded = calls.clone();
    let controls = app.control_actions();
    controls.on_execute_mpv_input_action(move |action| recorded.borrow_mut().push(action));
    let mappings =
        riina_core::key_bindings::parse("NEXT playlist-next\nPREV seek 1 exact\n").unwrap();
    install_dispatch(
        &app,
        Rc::new(Bindings::new(mappings)),
        crate::PlaybackStore::default(),
    );
    assert!(!controls.invoke_dispatch_remapped_media_step("NEXT".into()));
    assert!(controls.invoke_dispatch_remapped_media_step("PREV".into()));
    assert_eq!(
        calls.borrow().as_slice(),
        &[slint::SharedString::from("seek 1 exact")]
    );
    Ok(())
}

#[test]
fn shortcuts_work_while_the_layout_types_another_script() -> Result<(), slint::PlatformError> {
    use crate::keyboard_layout::set_us_key;
    use std::{cell::RefCell, rc::Rc};

    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let calls = Rc::new(RefCell::new(Vec::new()));
    let recorded = calls.clone();
    let controls = app.control_actions();
    controls.on_execute_mpv_input_action(move |action| recorded.borrow_mut().push(action));
    let mappings = riina_core::key_bindings::parse("x seek 1 exact\n{ seek 2 exact\n").unwrap();
    install_dispatch(
        &app,
        Rc::new(Bindings::new(mappings)),
        crate::PlaybackStore::default(),
    );
    let press = |typed: &str, shift| {
        controls.invoke_dispatch_key_binding(typed.into(), false, false, shift, false, false)
    };
    assert!(!press("ч", false));
    set_us_key(Some('x'));
    assert!(press("ч", false));
    set_us_key(Some('{'));
    assert!(press("Х", true));
    assert_eq!(
        slint_recorded_key("Х", Modifiers::NONE).as_deref(),
        Some("{")
    );
    set_us_key(None);
    assert_eq!(*calls.borrow(), ["seek 1 exact", "seek 2 exact"]);
    Ok(())
}

#[test]
fn duplicate_keys_keep_their_first_menu_position_and_last_action() {
    let mappings = [
        ("SPACE", "stop"),
        ("p", "cycle pause"),
        ("space", "cycle pause"),
    ]
    .map(|(key, action)| Mapping {
        key: key.into(),
        action: action.into(),
        kind: ActionKind::Mpv,
        comment: None,
    });
    let bindings = Bindings::new(mappings.to_vec());
    assert_eq!(bindings.get("SPACE").unwrap().action, "cycle pause");
    let rows = menu_shortcut_rows(&bindings);
    assert_eq!(rows[0].shortcut, shortcut_keys("SPACE").unwrap());
    assert_eq!(rows[1].shortcut, slint::Keys::default());
}

#[test]
fn malformed_modifier_sequences_do_not_override_unmodified_keys() {
    for malformed in ["Unknown+a", "Ctrl++a", "+a", "Ctrl+", "ThingMeta+a"] {
        assert_eq!(normalize_profile_key(malformed), "", "{malformed}");
        assert!(shortcut_keys(malformed).is_none(), "{malformed}");
        let mappings = [("a", "cycle pause"), (malformed, "stop")].map(|(key, action)| Mapping {
            key: key.into(),
            action: action.into(),
            kind: ActionKind::Mpv,
            comment: None,
        });
        let bindings = Bindings::new(mappings.to_vec());
        assert_eq!(bindings.get("a").unwrap().action, "cycle pause");
    }
}

/// Every key alias recognised by either the profile or the saved-filter table,
/// with the profile spelling each one produces today.
#[test]
fn profile_key_aliases_keep_their_recorded_spellings() {
    let recorded = crate::video_filter_window::tests::KEY_NAME_ALIASES
        .iter()
        .map(|alias| format!("{alias}={}", normalize_profile_key(alias)))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(
        recorded,
        "SPACE=SPACE space=SPACE TAB=TAB tab=tab LEFT=LEFT LEFTARROW=LEFT left=LEFT \
         RIGHT=RIGHT RIGHTARROW=RIGHT UP=UP UPARROW=UP DOWN=DOWN DOWNARROW=DOWN \
         ENTER=ENTER enter=ENTER RETURN=ENTER Return=ENTER ESC=ESC esc=ESC ESCAPE=ESC \
         Escape=ESC PGUP=PGUP PAGEUP=PGUP pageup=PGUP PGDWN=PGDWN PAGEDOWN=PGDWN BS=BS \
         BACKSPACE=BACKSPACE DEL=DEL DELETE=DELETE delete=delete"
    );
}
