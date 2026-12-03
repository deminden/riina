use super::Harness;
use riina_core::{Command, Playback};
use riina_test_support::TempDir;
use slint::ComponentHandle;

pub(super) fn exercise_script_key_ownership(
    profile: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    use riina_core::key_bindings::MpvInputOwner;
    use riina_ui::PlayerControlActions;

    let player = Harness::start(profile.join("mpv-console-routing/preferences.json"), false)?;
    crate::key_binding_preferences::install_player(
        &player.app,
        &riina_core::key_bindings::Settings {
            current_profile: "mpv Default".into(),
            ..Default::default()
        },
        crate::PlaybackStore::default(),
    );
    let controls = player.app.global::<PlayerControlActions>();
    let route = |key: &str| {
        controls.invoke_forward_mpv_script_key(key.into(), false, false, false, false, false)
    };
    assert!(!route("s"));
    controls.invoke_open_mpv_console();
    player.expect_idle();
    assert!(!route("s"));

    let mut state = Playback {
        mpv_console_available: true,
        ..Playback::default()
    };
    player.publish(state.clone())?;
    assert!(controls.invoke_dispatch_key_binding("`".into(), false, false, false, false, false));
    player.expect(Command::MpvInputAction(
        "script-binding console/enable".into(),
    ));
    assert!(route("H"));
    assert!(route("é"));
    assert!(controls.invoke_forward_mpv_script_key("é".into(), false, false, false, false, true));
    player.expect_idle();
    state.mpv_console_open = true;
    player.publish(state.clone())?;
    player.expect_idle();
    state.mpv_console_keys_active = true;
    player.publish(state.clone())?;
    player.expect(Command::MpvScriptKeys {
        owner: MpvInputOwner::Console,
        keys: vec!["H".into(), "é".into()],
    });

    assert!(route("Escape"));
    player.expect(Command::MpvScriptKeys {
        owner: MpvInputOwner::Console,
        keys: vec!["ESC".into()],
    });
    state.mpv_console_open = false;
    state.mpv_console_keys_active = false;
    state.mpv_statistics_keys = std::sync::Arc::new(vec!["2".into(), "ESC".into()]);
    player.publish(state)?;
    assert!(!route("s"));
    assert!(route("2"));
    player.expect(Command::MpvScriptKeys {
        owner: MpvInputOwner::Statistics,
        keys: vec!["2".into()],
    });
    Ok(())
}

#[test]
fn screenshot_bindings_use_the_players_capture_settings_and_ignore_key_repeat()
-> Result<(), Box<dyn std::error::Error>> {
    use riina_core::screenshot::{Binding, Content, Encoding, Format, Settings};
    use riina_ui::{PlayerControlActions, PlayerPreferences};

    i_slint_backend_testing::init_no_event_loop();
    let scratch = TempDir::new("screenshot-bindings")?;
    let player = Harness::start(scratch.path().join("preferences.json"), false)?;
    let directory = scratch.path().join("captures");
    let settings = Settings {
        directory: Some(directory.to_string_lossy().into_owned()),
        include_subtitles: false,
        ..Settings::default()
    };
    crate::screenshot_preferences::install(&player.app, &settings);
    crate::key_binding_preferences::install_player(
        &player.app,
        &riina_core::key_bindings::Settings {
            current_profile: "mpv Default".into(),
            ..Default::default()
        },
        crate::PlaybackStore::default(),
    );
    player.app.set_screenshot_available(true);
    let controls = player.app.global::<PlayerControlActions>();
    let dispatch = |ctrl, alt, shift, repeat| {
        let (control, meta) = crate::key_binding_preferences::slint_control_and_meta(ctrl, false);
        assert!(controls.invoke_dispatch_key_binding(
            "s".into(),
            control,
            alt,
            shift,
            meta,
            repeat
        ));
    };
    let directory = crate::platform::screenshot_directory(settings.directory.as_deref())?
        .to_string_lossy()
        .into_owned();
    dispatch(false, false, false, false);
    player.expect(Command::Screenshot {
        directory: directory.clone(),
        content: Content::Video,
        encoding: Encoding::default(),
    });
    for (ctrl, alt, shift, action) in [
        (true, false, false, "screenshot window"),
        (false, false, true, "screenshot video"),
        (false, true, false, "screenshot each-frame"),
    ] {
        dispatch(ctrl, alt, shift, false);
        player.expect(Command::ScreenshotBinding {
            directory: directory.clone(),
            default_content: Content::Video,
            encoding: Encoding::default(),
            binding: Binding::parse(action).unwrap(),
        });
        dispatch(ctrl, alt, shift, true);
        player.expect_idle();
    }
    player
        .app
        .global::<PlayerPreferences>()
        .set_screenshot_save_to_file(false);
    dispatch(true, false, false, false);
    player.expect_idle();
    let preferences = player.app.global::<PlayerPreferences>();
    preferences.set_screenshot_copy_to_clipboard(true);
    preferences.set_screenshot_format("avif".into());
    preferences.set_screenshot_template(
        scratch
            .path()
            .join("an absolute template %n")
            .to_string_lossy()
            .as_ref()
            .into(),
    );
    dispatch(true, false, false, false);
    let Command::ScreenshotBinding {
        directory: private_path,
        default_content,
        encoding,
        binding,
    } = player.engine.commands.try_recv()?
    else {
        panic!("Expected the clipboard-only screenshot command")
    };
    assert_ne!(private_path, directory);
    assert!(std::path::Path::new(&private_path).is_dir());
    assert_eq!(default_content, Content::Video);
    assert_eq!(encoding.format, Format::Avif);
    assert_eq!(encoding.template, "%n");
    assert_eq!(binding, Binding::parse("screenshot window").unwrap());
    player.expect_idle();
    Ok(())
}
