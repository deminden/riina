use super::*;
use riina_core::plugin::Manifest;
use riina_test_support::TempDir;
use std::{collections::BTreeMap, fs, time::Instant};

#[test]
fn playback_updates_keep_the_plugin_window_context_and_confirmed_mode_order() {
    let scratch = TempDir::new("plugin-window-context").unwrap();
    let directory = scratch
        .path()
        .join("Plugins/org.example.window-context.iinaplugin");
    fs::create_dir_all(&directory).unwrap();
    fs::write(
        directory.join("Info.json"),
        r#"{"name":"Window Context","identifier":"org.example.window-context","version":"1.0.0","author":{"name":"Test"},"entry":"main.js","permissions":[]}"#,
    )
    .unwrap();
    fs::write(
        directory.join("main.js"),
        r"const report = label => iina.log(label + ': ' + iina.core.window.loaded + ','
            + iina.core.window.frame?.width);
        report('activation');
        iina.event.on('iina.window-will-close', () => report('closing'));
        for (const [name, property] of [
            ['window-fs', 'fullscreen'], ['music-mode', 'music-mode'], ['pip', 'pip']
        ]) {
            iina.event.on('iina.' + name + '.changed', active => {
                Promise.resolve().then(() => {
                    const window = iina.core.window;
                    iina.log('mode ' + property + ': ' + active + ',' + window[property] + ','
                        + window.fullscreen + ',' + window['music-mode'] + ',' + window.pip);
                });
            });
        }",
    )
    .unwrap();
    let host = PluginHost::start(&scratch.path().join("preferences.json"), &[], &[]).unwrap();
    let handle = host.handle();
    handle
        .update_window_properties(BTreeMap::from([
            ("loaded".into(), serde_json::json!(true)),
            (
                "frame".into(),
                serde_json::json!({"width": 1040, "height": 585}),
            ),
        ]))
        .unwrap();
    handle
        .update_player_file_context(PluginPlayerFileContext::default().with_media_generation(1))
        .unwrap();
    handle
        .global
        .activate_after_update(
            Manifest::load_from_directory(&directory).unwrap(),
            directory,
        )
        .unwrap();
    handle
        .update_player_file_context(PluginPlayerFileContext::default().with_media_generation(2))
        .unwrap();
    let mut changes = vec![
        (PlayerWindowMode::Fullscreen, true),
        (PlayerWindowMode::Fullscreen, true),
        (PlayerWindowMode::Fullscreen, false),
        (PlayerWindowMode::MusicMode, true),
        (PlayerWindowMode::MusicMode, false),
        (PlayerWindowMode::PictureInPicture, true),
    ];
    handle.flush_window_modes(&mut changes);
    assert!(changes.is_empty());
    handle
        .notify_window_will_close(vec![(PlayerWindowMode::PictureInPicture, false)])
        .unwrap();
    drop(host);
    let messages = handle.drain_messages().unwrap();
    for expected in ["activation: true,1040", "closing: true,1040"] {
        assert!(
            messages.iter().any(|message| {
                matches!(message, PluginHostMessage::Log(text) if text.ends_with(expected))
            }),
            "Missing {expected:?} in {messages:?}"
        );
    }
    let mode_logs = messages
        .iter()
        .filter_map(|message| match message {
            PluginHostMessage::Log(text) => text.split_once("mode ").map(|(_, log)| log),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        mode_logs,
        [
            "fullscreen: true,true,true,false,false",
            "fullscreen: false,false,false,false,false",
            "music-mode: true,true,false,true,false",
            "music-mode: false,false,false,false,false",
            "pip: true,true,false,false,true",
            "pip: false,false,false,false,false",
        ],
    );
}

#[test]
fn enabled_plugin_entries_run_in_persisted_order_before_initial_media() {
    let directory = TempDir::new("plugin-order").unwrap();
    let root = directory.path();
    let plugins = root.join("Plugins");
    for (identifier, name) in [("z.last", "Alpha"), ("a.first", "Zulu")] {
        let directory = plugins.join(format!("{identifier}.iinaplugin"));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("Info.json"),
            format!(
                r#"{{"name":"{name}","identifier":"{identifier}","version":"1.0.0","author":{{"name":"Test"}},"entry":"main.js","permissions":[]}}"#
            ),
        )
        .unwrap();
        std::fs::write(
            directory.join("main.js"),
            format!("iina.log('{identifier}');"),
        )
        .unwrap();
    }
    let enabled_path = root.join("plugin-enabled.json");
    std::fs::write(&enabled_path, r#"["a.first","z.last"]"#).unwrap();
    std::fs::write(root.join("plugin-order.json"), r#"["z.last","a.first"]"#).unwrap();

    let mut host = PluginHost::prepare(&root.join("preferences.json"), &[], &[]).unwrap();
    let handle = host.handle();
    let (send, receive) = mpsc::sync_channel(1);
    host.handle().after_initial_plugins(move || {
        _ = send.send(handle.drain_messages());
    });
    host.start_player(None);
    let messages = receive
        .recv_timeout(Duration::from_secs(2))
        .unwrap()
        .unwrap();
    let activated = messages
        .iter()
        .filter_map(|message| match message {
            PluginHostMessage::Log(text) => {
                text.rsplit_once(": ").map(|(_, identifier)| identifier)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(activated, ["z.last", "a.first"]);
}

#[test]
fn shutdown_releases_a_bootstrap_plugin_waiting_for_a_dialog() {
    let scratch = TempDir::new("plugin-modal-shutdown").unwrap();
    let root = scratch.path();
    let directory = root.join("Plugins/org.example.modal.iinaplugin");
    fs::create_dir_all(&directory).unwrap();
    fs::write(
        directory.join("Info.json"),
        r#"{"name":"Modal","identifier":"org.example.modal","version":"1.0.0","author":{"name":"Test"},"entry":"main.js","permissions":[]}"#,
    )
    .unwrap();
    fs::write(
        directory.join("main.js"),
        "iina.utils.ask('Wait for user');",
    )
    .unwrap();
    fs::write(root.join("plugin-enabled.json"), r#"["org.example.modal"]"#).unwrap();
    let mut host = PluginHost::prepare(&root.join("preferences.json"), &[], &[]).unwrap();
    let (sender, receiver) = mpsc::sync_channel(1);
    host.handle()
        .ui
        .dialogs
        .install(move |request| sender.try_send(request).map_err(|_| "Dialog busy".into()));
    host.start_player(None);
    let request = receiver.recv_timeout(Duration::from_secs(2)).unwrap();
    let started = Instant::now();
    drop(host);
    assert!(started.elapsed() < Duration::from_secs(2));
    request.fail("Queued dialog closed".into());
}

#[test]
fn plugins_enabled_after_window_and_mpv_initialization_receive_events_once() {
    let directory = TempDir::new("late-plugin").unwrap();
    let root = directory.path();
    let directory = root.join("Plugins/org.example.late-load.iinaplugin");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("Info.json"),
        r#"{"name":"Late Load","identifier":"org.example.late-load","version":"1.0.0","author":{"name":"Test"},"entry":"main.js","permissions":[],"sidebarTab":{"name":"Late Sidebar"}}"#,
    )
    .unwrap();
    std::fs::write(
        directory.join("main.js"),
        "iina.event.on('iina.window-loaded', () => iina.log('late-window-loaded')); iina.event.on('iina.mpv-initialized', () => iina.log('late-mpv-initialized')); iina.event.on('mpv.start-file', () => iina.log('mpv-start-file')); iina.event.on('iina.plugin-overlay-loaded', () => iina.log('plugin-overlay-loaded')); iina.event.on('iina.thumbnails-ready', () => iina.log('thumbnails-ready')); iina.event.on('iina.window-will-close', () => iina.log('window-will-close'));",
    )
    .unwrap();

    let preferences_path = root.join("preferences.json");
    let host = PluginHost::start(&preferences_path, &[], &[]).unwrap();
    let handle = host.handle();
    let idle_deadline = Instant::now() + Duration::from_secs(2);
    while handle.has_active_sessions() {
        assert!(
            Instant::now() < idle_deadline,
            "Empty host did not become idle"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    let (wake, wakes) = mpsc::channel();
    handle.set_ui_waker(move || {
        // The test can finish waiting before the last callback is delivered.
        let _ = wake.send(());
    });
    handle
        .update_player_file_context(
            PluginPlayerFileContext::default()
                .with_core_version(serde_json::json!({"mpv": "mpv 0.41.0-git"})),
        )
        .unwrap();
    handle.notify_window_loaded().unwrap();
    handle.notify_window_loaded().unwrap();
    handle
        .global
        .enable(
            Manifest::load_from_directory(&directory).unwrap(),
            directory.clone(),
        )
        .unwrap();
    wakes.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(handle.has_active_sessions());
    let mut native = riina_core::Playback::default();
    native.record_mpv_event("start-file".into());
    handle
        .update_player_file_context(
            PluginPlayerFileContext::default()
                .with_core_version(serde_json::json!({"mpv": "mpv 0.41.0-git"}))
                .with_mpv_events(native.mpv_events),
        )
        .unwrap();
    handle.notify_plugin_overlay_loaded().unwrap();
    handle.notify_thumbnails_ready().unwrap();

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut messages = Vec::new();
    let received = |messages: &[PluginHostMessage], needle: &str| {
        messages
            .iter()
            .any(|message| matches!(message, PluginHostMessage::Log(text) if text.contains(needle)))
    };
    while Instant::now() < deadline
        && (!received(&messages, "late-window-loaded")
            || !received(&messages, "late-mpv-initialized")
            || !received(&messages, "mpv-start-file"))
    {
        messages.extend(handle.drain_messages().unwrap());
        std::thread::sleep(Duration::from_millis(10));
    }
    handle.notify_window_will_close(Vec::new()).unwrap();
    drop(host);
    messages.extend(handle.drain_messages().unwrap());
    assert!(received(&messages, "late-window-loaded"));
    assert!(received(&messages, "late-mpv-initialized"));
    assert!(received(&messages, "mpv-start-file"));
    assert!(received(&messages, "plugin-overlay-loaded"));
    assert!(received(&messages, "thumbnails-ready"));
    assert!(messages.iter().any(|message| {
        matches!(message, PluginHostMessage::Log(text) if text.contains("window-will-close"))
    }));
    assert_eq!(
        messages
            .iter()
            .filter(|message| matches!(message, PluginHostMessage::Log(text) if text.contains("late-window-loaded")))
            .count(),
        1
    );
    assert_eq!(
        messages
            .iter()
            .filter(|message| matches!(message, PluginHostMessage::Log(text) if text.contains("late-mpv-initialized")))
            .count(),
        1
    );
    assert_eq!(
        messages
            .iter()
            .filter(|message| matches!(message, PluginHostMessage::Log(text) if text.contains("mpv-start-file")))
            .count(),
        1
    );
    assert_eq!(
        messages
            .iter()
            .filter(|message| {
                matches!(
                    message,
                    PluginHostMessage::SidebarTabAdded { plugin_identifier, .. }
                        if plugin_identifier == "org.example.late-load"
                )
            })
            .count(),
        1
    );
}

#[test]
fn reload_all_restarts_only_enabled_plugin_entries() {
    let directory = TempDir::new("plugin-reload").unwrap();
    let root = directory.path();
    let directory = root.join("Plugins/org.example.reload.iinaplugin");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("Info.json"),
        r#"{"name":"Reload Test","identifier":"org.example.reload","version":"1.0.0","author":{"name":"Test"},"entry":"main.js","permissions":[]}"#,
    )
    .unwrap();
    std::fs::write(directory.join("main.js"), "iina.log('entry-started');").unwrap();
    let disabled_directory = root.join("Plugins/org.example.disabled.iinaplugin");
    std::fs::create_dir_all(&disabled_directory).unwrap();
    std::fs::write(
        disabled_directory.join("Info.json"),
        r#"{"name":"Disabled Test","identifier":"org.example.disabled","version":"1.0.0","author":{"name":"Test"},"entry":"main.js","permissions":[]}"#,
    )
    .unwrap();
    std::fs::write(
        disabled_directory.join("main.js"),
        "iina.log('disabled-entry-started');",
    )
    .unwrap();
    std::fs::write(
        root.join("plugin-enabled.json"),
        r#"["org.example.reload"]"#,
    )
    .unwrap();

    let preferences_path = root.join("preferences.json");
    let host = PluginHost::start(&preferences_path, &[], &[]).unwrap();
    let handle = host.handle();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut messages = Vec::new();
    while Instant::now() < deadline
        && messages
            .iter()
            .filter(|message| {
                matches!(message, PluginHostMessage::Log(text) if text.contains("entry-started"))
            })
            .count()
            < 1
    {
        messages.extend(handle.drain_messages().unwrap());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(messages.iter().any(
        |message| matches!(message, PluginHostMessage::Log(text) if text.contains("entry-started"))
    ));

    handle.reload_all().unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline
        && (messages
            .iter()
            .filter(|message| {
                matches!(message, PluginHostMessage::Log(text) if text.contains("entry-started"))
            })
            .count()
            < 2
            || !messages.iter().any(|message| {
                matches!(message, PluginHostMessage::Status(text) if text.contains("Reloaded 1 enabled plugin"))
            }))
    {
        messages.extend(handle.drain_messages().unwrap());
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(host);
    messages.extend(handle.drain_messages().unwrap());
    assert_eq!(
        messages
            .iter()
            .filter(|message| {
                matches!(message, PluginHostMessage::Log(text) if text.contains("entry-started"))
            })
            .count(),
        2
    );
    assert!(messages.iter().any(|message| {
        matches!(message, PluginHostMessage::Status(text) if text.contains("Reloaded 1 enabled plugin"))
    }));
    assert!(!messages.iter().any(|message| {
        matches!(message, PluginHostMessage::Log(text) if text.contains("disabled-entry-started"))
    }));
}

#[test]
fn plugin_menu_actions_from_both_runtime_scopes_reach_their_owner() {
    let directory = TempDir::new("plugin-menu").unwrap();
    let root = directory.path();
    let directory = root.join("Plugins/org.example.menu.iinaplugin");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("Info.json"),
        r#"{"name":"Menu Test","identifier":"org.example.menu","version":"1.0.0","author":{"name":"Test"},"entry":"main.js","globalEntry":"global.js","permissions":[]}"#,
    )
    .unwrap();
    std::fs::write(
        directory.join("main.js"),
        r"
        iina.event.on('iina.menu-update', () => iina.log('plugin-menu-opened'));
        iina.event.on('iina.window-will-close', () => {});
        if (iina.mpv.getFlag('missing') !== false || iina.mpv.getNumber('missing') !== 0 ||
            iina.mpv.getString('missing') !== null || iina.mpv.getNative('missing') !== null) {
            throw Error('unexpected mpv getter fallback');
        }
        iina.menu.addItem(iina.menu.item('Run action', () => iina.log('menu-action-ran')));
        iina.playlist.registerMenuItemBuilder(rows => {
            const submenu = iina.menu.item('Tools', null);
            submenu.addSubMenuItem(iina.menu.item(rows.join(','), () => {
                iina.log('playlist-action-ran:' + rows.join(','));
            }, {selected: true}));
            const blocked = iina.menu.item('Blocked', () => iina.log('blocked-ran'), {
                enabled: false
            });
            return [submenu, iina.menu.separator(), blocked];
        });
        ",
    )
    .unwrap();
    std::fs::write(
        directory.join("global.js"),
        r"
        if (iina.playlist !== undefined || iina.mpv !== undefined) {
            throw Error('unexpected global player API');
        }
        iina.menu.addItem(iina.menu.item('Global action', () => iina.log('global-menu-action-ran')));
        ",
    )
    .unwrap();
    std::fs::write(root.join("plugin-enabled.json"), r#"["org.example.menu"]"#).unwrap();

    let preferences_path = root.join("preferences.json");
    let global = GlobalHost::start_with_windowless(&preferences_path, false).unwrap();
    let mut host =
        PluginHost::prepare_for_application(&preferences_path, &[], &[], global.handle(), None)
            .unwrap();
    host.start_player(None);
    let handle = host.handle();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut messages = Vec::new();
    while Instant::now() < deadline
        && !(messages.iter().any(|message| {
            matches!(message,
            PluginHostMessage::PluginMenuUpdated { plugin_identifier, global: false, items, .. }
                if plugin_identifier == "org.example.menu"
                    && items.iter().any(|item| item.title == "Run action"))
        }) && messages.iter().any(|message| {
            matches!(message,
                PluginHostMessage::PluginMenuUpdated { plugin_identifier, global: true, items, .. }
                    if plugin_identifier == "org.example.menu"
                        && items.iter().any(|item| item.title == "Global action"))
        }))
    {
        messages.extend(handle.drain_messages().unwrap());
        std::thread::sleep(Duration::from_millis(10));
    }
    let player_menu_id = messages.iter().find_map(|message| match message {
        PluginHostMessage::PluginMenuUpdated {
            plugin_identifier,
            global: false,
            items,
            ..
        } if plugin_identifier == "org.example.menu" => items
            .iter()
            .find(|item| item.title == "Run action")
            .map(|item| item.id.clone()),
        _ => None,
    });
    let global_menu_id = messages.iter().find_map(|message| match message {
        PluginHostMessage::PluginMenuUpdated {
            plugin_identifier,
            global: true,
            items,
            ..
        } if plugin_identifier == "org.example.menu" => items
            .iter()
            .find(|item| item.title == "Global action")
            .map(|item| item.id.clone()),
        _ => None,
    });
    let (Some(player_menu_id), Some(global_menu_id)) = (player_menu_id, global_menu_id) else {
        panic!(
            "Both player and global plugin menu snapshots should be available; messages: {messages:#?}"
        );
    };
    assert!(global.handle().menus().is_empty());
    handle
        .activate_plugin_menu_item("org.example.menu".into(), false, player_menu_id)
        .unwrap();
    handle
        .activate_plugin_menu_item("org.example.menu".into(), true, global_menu_id)
        .unwrap();
    handle.notify_menu_update().unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline
        && !(messages.iter().any(|message| {
            matches!(message,
            PluginHostMessage::Log(text) if text.contains("menu-action-ran"))
        }) && messages.iter().any(|message| {
            matches!(message,
                PluginHostMessage::Log(text) if text.contains("plugin-menu-opened"))
        }) && messages.iter().any(|message| {
            matches!(message,
                PluginHostMessage::Log(text) if text.contains("global-menu-action-ran"))
        }))
    {
        messages.extend(handle.drain_messages().unwrap());
        std::thread::sleep(Duration::from_millis(10));
    }
    verify_playlist_menu_actions(&handle);
    drop(host);
    messages.extend(handle.drain_messages().unwrap());
    assert!(messages.iter().any(|message| matches!(message,
        PluginHostMessage::Log(text) if text.contains("menu-action-ran")
    )));
    assert!(messages.iter().any(|message| matches!(message,
        PluginHostMessage::Log(text) if text.contains("plugin-menu-opened")
    )));
    assert!(messages.iter().any(|message| matches!(message,
        PluginHostMessage::Log(text) if text.contains("global-menu-action-ran")
    )));
    let playlist_actions = messages
        .iter()
        .filter_map(|message| match message {
            PluginHostMessage::Log(text)
                if text.contains("playlist-action-ran:") || text.ends_with(": blocked-ran") =>
            {
                Some(text.as_str())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        playlist_actions,
        ["org.example.menu: playlist-action-ran:0,2"]
    );
}

fn verify_playlist_menu_actions(handle: &PluginHostHandle) {
    let build = |request, indices| {
        let (ready, result) = mpsc::sync_channel(1);
        handle
            .build_playlist_menu(request, indices, move |items| {
                let _ = ready.send(items);
            })
            .unwrap();
        let mut contributions = result.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(contributions.len(), 1);
        let menu = contributions.pop().unwrap();
        assert_eq!(menu.identifier, "org.example.menu");
        menu.items
    };
    let blank = build(10, Vec::new());
    assert!(blank[0].items[0].title.is_empty());
    let items = build(11, vec![0, 2]);
    assert!(items[1].separator);
    assert!(!items[2].enabled);
    let action = &items[0].items[0];
    assert!(action.selected);
    assert_eq!(action.title, "0,2");
    for (request, id) in [(10, &action.id), (11, &action.id), (11, &action.id)] {
        handle
            .activate_playlist_menu_item(request, "org.example.menu".into(), id.clone())
            .unwrap();
    }
    handle.notify_window_will_close(Vec::new()).unwrap();
}

#[test]
fn enabled_global_realms_start_before_any_player_joins() {
    let scratch = TempDir::new("windowless-application-plugin").unwrap();
    let profile = scratch.path().join("preferences.json");
    for identifier in ["org.example.enabled", "org.example.disabled"] {
        let package = scratch
            .path()
            .join("Plugins")
            .join(format!("{identifier}.iinaplugin"));
        fs::create_dir_all(&package).unwrap();
        fs::write(
            package.join("Info.json"),
            serde_json::json!({
                "name": identifier,
                "identifier": identifier,
                "version": "1",
                "author": {"name": "Test"},
                "entry": "main.js",
                "globalEntry": "main.js",
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            package.join("main.js"),
            r"
                iina.standaloneWindow.simpleMode();
                iina.standaloneWindow.setContent('Startup view');
                iina.standaloneWindow.open();
                iina.global.createPlayerInstance({label: 'Startup player', disableUI: true});
                let hits = 0;
                const tools = iina.menu.item('Windowless tools', null);
                tools.addSubMenuItem(iina.menu.item('Run', item => {
                    iina.standaloneWindow.setContent(`Action count: ${++hits}`);
                    item.selected = false;
                }, {selected: true}));
                const blocked = iina.menu.item('Blocked', null, {enabled: false});
                blocked.addSubMenuItem(iina.menu.item('Disabled action', () => { hits++; }));
                iina.menu.addItem(tools);
                iina.menu.addItem(blocked);
            ",
        )
        .unwrap();
    }
    fs::write(
        scratch.path().join("plugin-enabled.json"),
        r#"["org.example.enabled"]"#,
    )
    .unwrap();

    let global = GlobalHost::start_with_windowless(&profile, true).unwrap();
    let handle = global.handle();
    let (wake, ready) = mpsc::sync_channel(16);
    handle.set_ui_waker(move || {
        let _ = wake.try_send(());
    });
    handle.load_enabled_globals().unwrap();
    let mut tickets = Vec::new();
    let presentation = wait_for_windowless_work(&ready, || {
        tickets.extend(handle.take_player_launches());
        if tickets.is_empty() {
            return None;
        }
        handle
            .ui
            .windows
            .live_entries()
            .iter()
            .find_map(|entry| entry.snapshot(None).filter(|view| view.visible))
    });
    assert_eq!(tickets.len(), 1);
    assert_eq!(tickets[0].package, "org.example.enabled");
    assert_eq!(tickets[0].options.label.as_deref(), Some("Startup player"));
    assert!(matches!(
        presentation.document,
        riina_core::plugin_window::Document::Simple { .. }
    ));
    let (_, realms) = handle.ui.developer.list(0).unwrap();
    assert_eq!(realms.len(), 1);
    assert_eq!(realms[0].1, "org.example.enabled (Global)");
    let initial_realm = realms[0].0;

    let menus: Vec<GlobalMenu> = wait_for_windowless_work(&ready, || {
        let menus = handle.menus();
        (menus.first()?.items.len() == 2).then_some(menus)
    });
    assert_eq!(menus.len(), 1);
    assert_eq!(menus[0].package, "org.example.enabled");
    assert_eq!(menus[0].title, "org.example.enabled");
    let first = &menus[0];
    assert_eq!(first.items[0].title, "Windowless tools");
    assert!(first.items[0].items[0].selected);
    assert!(!first.items[1].enabled);
    for parent in [1, 0] {
        handle
            .activate_idle_menu(
                first.package.clone(),
                first.generation,
                first.items[parent].items[0].id.clone(),
            )
            .unwrap();
    }
    wait_for_windowless_work(&ready, || {
        has_action_content(&handle, "Action count: 1")?;
        (!handle.menus()[0].items[0].items[0].selected).then_some(())
    });

    handle.reload_all().unwrap();
    wait_for_windowless_work(&ready, || {
        tickets.extend(handle.take_player_launches());
        (!tickets[0].is_open()
            && tickets.len() == 2
            && handle
                .ui
                .developer
                .list(0)
                .is_some_and(|(_, realms)| realms.len() == 1 && realms[0].0 != initial_realm))
        .then_some(())
    });
    let reloaded = wait_for_windowless_work(&ready, || {
        handle
            .menus()
            .into_iter()
            .find(|menu| menu.generation != first.generation && menu.items.len() == 2)
    });
    let id = reloaded.items[0].items[0].id.clone();
    assert_eq!(id, first.items[0].items[0].id);
    for generation in [first.generation, reloaded.generation] {
        handle
            .activate_idle_menu(reloaded.package.clone(), generation, id.clone())
            .unwrap();
    }
    wait_for_windowless_work(&ready, || has_action_content(&handle, "Action count: 1"));

    handle.disable("org.example.enabled".into()).unwrap();
    wait_for_windowless_work(&ready, || {
        (!tickets[1].is_open()
            && handle.ui.windows.live_entries().is_empty()
            && handle.menus().is_empty())
        .then_some(())
    });
}

fn has_action_content(handle: &GlobalHandle, expected: &str) -> Option<()> {
    handle.ui.windows.live_entries().iter().find_map(|entry| {
        let view = entry.snapshot(None)?;
        let riina_core::plugin_window::Document::Simple { content, .. } = view.document else {
            return None;
        };
        (content.as_deref() == Some(expected)).then_some(())
    })
}

fn wait_for_windowless_work<T>(
    ready: &mpsc::Receiver<()>,
    mut observe: impl FnMut() -> Option<T>,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(result) = observe() {
            return result;
        }
        ready
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("The application did not receive a plugin wake");
    }
}

#[test]
fn global_entry_owns_managed_players_and_routes_each_kind_of_message() {
    let scratch = TempDir::new("application-plugin").unwrap();
    let root = scratch.path();
    let profile = root.join("preferences.json");
    let identifier = "org.example.shared";
    let package = root.join("Plugins/org.example.shared.iinaplugin");
    fs::create_dir_all(&package).unwrap();
    fs::write(
        package.join("Info.json"),
        r#"{"name":"Shared","identifier":"org.example.shared","version":"1.0.0","author":{"name":"Test"},"entry":"main.js","globalEntry":"global.js","permissions":[]}"#,
    )
    .unwrap();
    fs::write(
        package.join("global.js"),
        r"if (iina.global.createPlayerInstance({url: 'https://example.invalid/video'}) !== false)
            throw new Error('An ungranted URL was accepted');
        const left = iina.global.createPlayerInstance({label: 'Left', disableUI: true,
            disableWindowAnimation: true});
        const right = iina.global.createPlayerInstance({label: 'Right', enablePlugins: true});
        if (left !== 1 || right !== 2) throw new Error('Wrong instance IDs');
        iina.global.postMessage(left, 'count', 10);
        iina.global.postMessage(right, 'count', 20);
        iina.global.onMessage('receipt', (_, sender) => iina.global.postMessage('0', 'sender', sender));
        let count = 0;
        iina.global.onMessage('tick', (_, sender) => iina.global.postMessage(sender, 'count', ++count));
        iina.menu.addItem(iina.menu.item('Broadcast', () => iina.global.postMessage(null, 'count', 50)));",
    )
    .unwrap();
    fs::write(
        package.join("main.js"),
        r"const label = iina.global.getLabel();
        iina.global.onMessage('count', count => {
            iina.log(label + ': count ' + count);
            if (count === 10 || count === 20) iina.global.postMessage('receipt', count);
        });
        iina.global.onMessage('sender', sender => iina.log('sender ' + sender));
        iina.event.on('iina.menu-update', () => iina.global.postMessage('tick', null));",
    )
    .unwrap();
    fs::write(
        root.join("plugin-enabled.json"),
        r#"["org.example.extra","org.example.shared"]"#,
    )
    .unwrap();

    let extra = root.join("Plugins/org.example.extra.iinaplugin");
    fs::create_dir_all(&extra).unwrap();
    fs::write(extra.join("Info.json"),
        r#"{"name":"Extra","identifier":"org.example.extra","version":"1.0.0","author":{"name":"Test"},"entry":"main.js","permissions":[]}"#).unwrap();
    fs::write(extra.join("main.js"), "").unwrap();

    let global = GlobalHost::start(&profile).unwrap();
    let open = |managed| {
        let mut host =
            PluginHost::prepare_for_application(&profile, &[], &[], global.handle(), managed)
                .unwrap();
        let handle = host.handle();
        host.start_player(None);
        (host, handle)
    };
    let (first, first_handle) = open(None);
    let first_item = wait_for_global_item(&first_handle, "Broadcast");
    let tickets = global.handle().take_player_launches();
    let [left, right] = tickets.as_slice() else {
        panic!("Expected two managed players");
    };
    assert!(left.options.disable_ui && left.options.disable_window_animation);
    assert!(left.options.source.is_none());
    let (left_player, left_handle) = open(Some(left.clone()));
    wait_for_log(&left_handle, "Left: count 10");
    wait_for_log(&first_handle, "sender 1-org.example.shared");
    let (right_player, right_handle) = open(Some(right.clone()));
    wait_for_log(&right_handle, "Right: count 20");
    wait_for_log(&first_handle, "sender 2-org.example.shared");
    assert_eq!(left_handle.ui.developer.list(0).unwrap().1.len(), 1);
    assert_eq!(right_handle.ui.developer.list(0).unwrap().1.len(), 2);

    let (second, second_handle) = open(None);
    let second_item = wait_for_global_item(&second_handle, "Broadcast");
    assert_eq!(first_item, second_item);
    assert_eq!(global.handle().ui.developer.list(0).unwrap().1.len(), 1);
    first_handle.notify_menu_update().unwrap();
    wait_for_log(&first_handle, "null: count 1");
    second_handle
        .activate_plugin_menu_item(identifier.into(), true, second_item)
        .unwrap();
    wait_for_log(&left_handle, "Left: count 50");
    wait_for_log(&right_handle, "Right: count 50");

    drop(first);
    second_handle.notify_menu_update().unwrap();
    assert_no_broadcast_to_ordinary(&second_handle);
    drop(left_player);
    assert!(!left.is_open());
    assert!(right.is_open());

    fs::write(
        package.join("global.js"),
        r"iina.menu.addItem(iina.menu.item('After reload', () => {}));",
    )
    .unwrap();
    second_handle.reload_all().unwrap();
    wait_for_global_item(&second_handle, "After reload");
    assert!(!right.is_open());
    drop(right_player);

    second_handle
        .global
        .suspend_for_update(identifier.into())
        .unwrap();
    assert!(global.handle().ui.developer.list(0).unwrap().1.is_empty());
    assert_eq!(second_handle.ui.developer.list(0).unwrap().1.len(), 1);
    second_handle
        .global
        .activate_after_update(Manifest::load_from_directory(&package).unwrap(), package)
        .unwrap();
    wait_for_global_item(&second_handle, "After reload");
    drop(second);
}

fn wait_for_global_item(handle: &PluginHostHandle, title: &str) -> String {
    wait_for_host_message(handle, |message| match message {
        PluginHostMessage::PluginMenuUpdated {
            global: true,
            items,
            ..
        } => items
            .into_iter()
            .find(|item| item.title == title)
            .map(|item| item.id),
        _ => None,
    })
}

fn wait_for_log(handle: &PluginHostHandle, expected: &str) {
    wait_for_host_message(handle, |message| {
        matches!(message, PluginHostMessage::Log(text) if text.ends_with(expected)).then_some(())
    });
}

fn assert_no_broadcast_to_ordinary(handle: &PluginHostHandle) {
    wait_for_host_message(handle, |message| match message {
        PluginHostMessage::Log(text) => {
            assert!(!text.ends_with("null: count 50"));
            text.ends_with("null: count 2").then_some(())
        }
        _ => None,
    });
}

fn wait_for_host_message<T>(
    handle: &PluginHostHandle,
    select: impl Fn(PluginHostMessage) -> Option<T>,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(value) = handle
            .drain_messages()
            .unwrap()
            .into_iter()
            .find_map(&select)
        {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "Timed out waiting for a plugin host message"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn plugin_events_preserve_native_order_and_distinguish_reload_from_a_file_load() {
    let scratch = TempDir::new("plugin-event-order").unwrap();
    let root = scratch.path();
    let package = root.join("Plugins/org.example.event-order.iinaplugin");
    fs::create_dir_all(&package).unwrap();
    fs::write(
        package.join("Info.json"),
        r#"{"name":"Event Order","identifier":"org.example.event-order","version":"1.0.0","author":{"name":"Test"},"entry":"main.js","permissions":[]}"#,
    )
    .unwrap();
    fs::write(
        package.join("main.js"),
        r"
        const pending = [];
        for (const name of [
            'iina.window-loaded', 'iina.mpv-initialized', 'iina.file-loaded', 'iina.file-started',
            'mpv.start-file', 'mpv.pause.changed', 'mpv.property-change', 'mpv.unavailable.changed'
        ]) {
            iina.event.on(name, (...args) => pending.push([name, args]));
        }
        iina.event.on('iina.menu-update', () => iina.log(JSON.stringify(pending.splice(0))));
        ",
    )
    .unwrap();
    fs::write(
        root.join("plugin-enabled.json"),
        r#"["org.example.event-order"]"#,
    )
    .unwrap();

    let mut host = PluginHost::prepare(&root.join("preferences.json"), &[], &[]).unwrap();
    let handle = host.handle();
    handle.notify_window_loaded().unwrap();
    let mut state = riina_core::Playback::default();
    state.record_mpv_event("start-file".into());
    state.record_mpv_property("pause".into(), serde_json::json!(true), 4);
    state.record_mpv_event("property-change".into());
    state.record_mpv_property("pause".into(), serde_json::json!(false), 5);
    state.record_mpv_event("property-change".into());
    state.record_mpv_property("unavailable".into(), serde_json::Value::Null, 4);
    state.record_mpv_event("property-change".into());
    let context = PluginPlayerFileContext::default()
        .with_media_generation(1)
        .with_media_phase(riina_core::Phase::Playing)
        .with_core_version(serde_json::json!({"mpv": "mpv 0.41.0"}))
        .with_core_snapshot(
            BTreeMap::from([("url".into(), serde_json::json!("file:///media/clip.mkv"))]),
            Vec::new(),
        )
        .with_mpv_events(state.mpv_events);
    handle.update_player_file_context(context.clone()).unwrap();
    host.start_player(None);
    let read_events = || {
        handle.notify_menu_update().unwrap();
        wait_for_host_message(&handle, |message| {
            let PluginHostMessage::Log(text) = message else {
                return None;
            };
            serde_json::from_str::<serde_json::Value>(
                text.strip_prefix("org.example.event-order: ")?,
            )
            .ok()
        })
    };
    assert_eq!(
        read_events(),
        serde_json::json!([
            ["iina.window-loaded", []],
            ["iina.mpv-initialized", []],
            ["iina.file-started", []],
            ["iina.file-loaded", ["file:///media/clip.mkv"]],
            ["mpv.start-file", []],
            ["mpv.pause.changed", [true]],
            ["mpv.property-change", []],
            ["mpv.pause.changed", [false]],
            ["mpv.property-change", []],
            ["mpv.unavailable.changed", [null]],
            ["mpv.property-change", []]
        ]),
    );

    let reload = || {
        handle
            .global
            .change_and_wait(PackageChange::Reload(BTreeSet::new()))
            .unwrap()
    };
    reload();
    assert_eq!(
        read_events(),
        serde_json::json!([
            ["iina.window-loaded", []],
            ["iina.mpv-initialized", []],
            ["iina.file-loaded", []],
            ["iina.file-started", []]
        ]),
    );

    handle
        .update_player_file_context(context.with_media_phase(riina_core::Phase::Paused))
        .unwrap();
    reload();
    assert_eq!(
        read_events(),
        serde_json::json!([["iina.window-loaded", []], ["iina.mpv-initialized", []]])
    );
}

#[test]
fn core_ui_visibility_messages_reach_the_player_ui() {
    assert_eq!(
        host_message("plugin", "Plugin", UiEffect::SetUiVisibility(true)),
        PluginHostMessage::SetUiVisibility(true)
    );
}

#[test]
fn plugin_osd_keeps_the_package_display_name() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = TempDir::new("plugin-osd-attribution")?;
    let root = scratch.path();
    let identifier = "org.example.feedback";
    let package = root.join("Plugins/org.example.feedback.iinaplugin");
    fs::create_dir_all(&package)?;
    let manifest = serde_json::json!({
        "name": "Examples & tools",
        "identifier": identifier,
        "version": "1.0.0",
        "author": {"name": "Test"},
        "entry": "main.js",
        "permissions": ["show-osd"],
    });
    fs::write(package.join("Info.json"), manifest.to_string())?;
    fs::write(package.join("main.js"), "iina.core.osd('Ready');")?;
    fs::write(
        root.join("plugin-enabled.json"),
        r#"["org.example.feedback"]"#,
    )?;
    fs::write(
        root.join("plugin-permissions.json"),
        r#"{"org.example.feedback":["show-osd"]}"#,
    )?;
    let host = PluginHost::start(&root.join("preferences.json"), &[], &[])?;
    let displayed = wait_for_host_message(&host.handle(), |message| match message {
        PluginHostMessage::ShowOsd {
            message,
            plugin_name,
            media_generation,
        } => Some((message, plugin_name, media_generation)),
        _ => None,
    });
    assert_eq!(
        displayed,
        ("Ready".into(), "Examples & tools".into(), Some(0))
    );
    Ok(())
}

#[test]
fn an_old_overlay_cannot_deliver_messages_to_a_reloaded_plugin() {
    let scratch = TempDir::new("overlay-realm-routing").unwrap();
    let root = scratch.path();
    let identifier = "org.example.overlay";
    let package = root.join("Plugins/org.example.overlay.iinaplugin");
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("Info.json"), r#"{"name":"Overlay","identifier":"org.example.overlay","version":"1.0.0","author":{"name":"Test"},"entry":"main.js","permissions":["video-overlay"]}"#).unwrap();
    fs::write(
        package.join("main.js"),
        "iina.overlay.simpleMode(); iina.overlay.onMessage('reply', iina.log);",
    )
    .unwrap();
    fs::write(
        root.join("plugin-enabled.json"),
        r#"["org.example.overlay"]"#,
    )
    .unwrap();
    fs::write(
        root.join("plugin-permissions.json"),
        r#"{"org.example.overlay":["video-overlay"]}"#,
    )
    .unwrap();
    let host = PluginHost::start(&root.join("preferences.json"), &[], &[]).unwrap();
    let handle = host.handle();
    let wait_for_route = || {
        wait_for_host_message(&handle, |message| match message {
            PluginHostMessage::Overlay {
                route,
                effect: OverlayEffect::EnterSimpleMode,
                ..
            } => Some(route),
            _ => None,
        })
    };
    let old = wait_for_route();
    handle
        .deliver_overlay_message(
            old.clone(),
            "reply".into(),
            serde_json::json!("first reply"),
        )
        .unwrap();
    wait_for_log(&handle, "first reply");
    handle.global.suspend_for_update(identifier.into()).unwrap();
    handle
        .global
        .activate_after_update(Manifest::load_from_directory(&package).unwrap(), package)
        .unwrap();
    let updated = wait_for_route();
    assert_ne!(old.realm, updated.realm);
    handle
        .deliver_overlay_message(old, "reply".into(), serde_json::json!("late reply"))
        .unwrap();
    handle
        .deliver_overlay_message(updated, "reply".into(), serde_json::json!("new reply"))
        .unwrap();
    wait_for_host_message(&handle, |message| match message {
        PluginHostMessage::Log(text) => {
            assert!(!text.ends_with("late reply"));
            text.ends_with("new reply").then_some(())
        }
        _ => None,
    });
}

#[test]
fn an_old_sidebar_cannot_deliver_messages_to_a_reloaded_plugin() {
    let scratch = TempDir::new("sidebar-realm-routing").unwrap();
    let root = scratch.path();
    let identifier = "org.example.sidebar";
    let package = root.join("Plugins/org.example.sidebar.iinaplugin");
    fs::create_dir_all(&package).unwrap();
    fs::write(
        package.join("Info.json"),
        serde_json::json!({
            "name": "Sidebar", "identifier": identifier, "version": "1.0.0",
            "author": {"name": "Test"}, "entry": "main.js", "permissions": [],
            "sidebarTab": {"name": "Sidebar"}
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        package.join("main.js"),
        "iina.sidebar.loadFile('index.html'); iina.sidebar.onMessage('reply', iina.log);",
    )
    .unwrap();
    fs::write(package.join("index.html"), "<p>Sidebar</p>").unwrap();
    fs::write(
        root.join("plugin-enabled.json"),
        serde_json::json!([identifier]).to_string(),
    )
    .unwrap();
    let host = PluginHost::start(&root.join("preferences.json"), &[], &[]).unwrap();
    let handle = host.handle();
    let wait_for_route = || {
        wait_for_host_message(&handle, |message| match message {
            PluginHostMessage::Sidebar {
                route,
                effect: PluginSidebarEffect::LoadFile(_),
                ..
            } => Some(route),
            _ => None,
        })
    };
    let send_reply = |route, reply| {
        handle
            .deliver_sidebar_message(route, "reply".into(), serde_json::json!(reply))
            .unwrap();
    };
    let old = wait_for_route();
    send_reply(old.clone(), "first reply");
    wait_for_log(&handle, "first reply");
    handle.global.suspend_for_update(identifier.into()).unwrap();
    handle
        .global
        .activate_after_update(Manifest::load_from_directory(&package).unwrap(), package)
        .unwrap();
    let updated = wait_for_route();
    assert_ne!(old.realm, updated.realm);
    send_reply(old, "late reply");
    send_reply(updated, "new reply");
    wait_for_host_message(&handle, |message| match message {
        PluginHostMessage::Log(text) => {
            assert!(!text.ends_with("late reply"));
            text.ends_with("new reply").then_some(())
        }
        _ => None,
    });
}
