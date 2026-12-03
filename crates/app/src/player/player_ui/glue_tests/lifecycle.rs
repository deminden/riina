use super::{ApplicationServices, Harness, InitialMedia, SessionResource};
use riina_core::{Command, Playback, Preferences};
use slint::ComponentHandle;
use std::{cell::RefCell, path::Path, rc::Rc, time::Duration};

pub(in crate::player::player_ui) struct DropProbe(&'static str, Rc<RefCell<Vec<&'static str>>>);

impl Drop for DropProbe {
    fn drop(&mut self) {
        self.1.borrow_mut().push(self.0);
    }
}

pub(super) fn exercise_teardown(profile: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let order = Rc::new(RefCell::new(Vec::new()));
    let Harness { mut session, .. } =
        Harness::start(profile.join("teardown/preferences.json"), false)?;
    session.player = Some(SessionResource::Recorded(DropProbe(
        "player",
        order.clone(),
    )));
    session._presentation = Some(SessionResource::Recorded(DropProbe(
        "presentation",
        order.clone(),
    )));
    drop(session);
    assert_eq!(&*order.borrow(), &["player", "presentation"]);
    Ok(())
}

pub(super) fn exercise_shared_volume(profile: &Path) -> Result<(), Box<dyn std::error::Error>> {
    use riina_core::RememberedVolume;

    let path = profile.join("shared-volume/preferences.json");
    let application = ApplicationServices::default();
    let start = || {
        Harness::start_in_application(
            path.clone(),
            false,
            InitialMedia::default(),
            application.clone(),
            None,
        )
    };
    let first = start()?;
    let second = start()?;
    let accepted = RememberedVolume {
        revision: 2,
        level: 68.0,
    };
    first.publish(Playback {
        volume: accepted.level,
        remembered_volume: Some(accepted),
        ..Default::default()
    })?;
    assert!(!path.exists());
    assert_eq!(
        second.session.preference_state.volume.pending_level(),
        Some(68.0)
    );
    second.publish(Playback {
        volume: 37.0,
        remembered_volume: Some(RememberedVolume {
            revision: 1,
            level: 37.0,
        }),
        ..Default::default()
    })?;
    assert_eq!(
        second.session.preference_state.volume.pending_level(),
        Some(68.0)
    );
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(200));
    assert_eq!(second.session.preference_state.volume.pending_level(), None);
    assert_eq!(
        crate::preference_load::load(&path)?.preferences.volume,
        68.0
    );

    first.engine.publish(Playback {
        volume: 42.0,
        remembered_volume: Some(RememberedVolume {
            revision: 3,
            level: 42.0,
        }),
        ..Default::default()
    });
    first.session.save(&first.app)?;
    second.session.save(&second.app)?;
    assert_eq!(
        crate::preference_load::load(&path)?.preferences.volume,
        42.0
    );
    Ok(())
}

pub(super) fn exercise_idle_managed_player(
    profile: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    use crate::plugins::plugin_players::{Options, Ticket};
    use riina_core::Phase;

    let ticket = Ticket::new(
        "org.example.visibility".into(),
        1,
        Options {
            source: None,
            label: None,
            enable_plugins: false,
            disable_ui: true,
            disable_window_animation: false,
        },
    );
    let harness = Harness::start_with_media(
        profile.join("managed/preferences.json"),
        false,
        InitialMedia::for_plugin(ticket),
    )?;
    harness.publish(Playback::default())?;
    assert!(!harness.app.window().is_visible());
    assert!(
        harness
            .app
            .global::<riina_ui::PlayerControlsState>()
            .get_plugin_ui_disabled()
    );
    harness.publish(Playback {
        generation: 1,
        phase: Phase::Loading,
        ..Playback::default()
    })?;
    assert!(harness.app.window().is_visible());
    harness.app.hide()?;
    harness.publish(Playback {
        generation: 2,
        phase: Phase::Paused,
        ..Playback::default()
    })?;
    assert!(!harness.app.window().is_visible());
    Ok(())
}

pub(super) fn exercise_startup(profile: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let path = profile.join("configured/preferences.json");
    let prefs = Preferences {
        resume_last_position: false,
        pause_when_open: true,
        video_threads: 4,
        subtitle_font_size: 48.0,
        volume_boost: true,
        hdr_enabled: false,
        audio: riina_core::audio_preferences::Settings {
            driver: riina_core::audio_preferences::Driver::Default,
            device: "wasapi/detached".into(),
            ..Default::default()
        },
        advanced: riina_core::advanced_preferences::Settings {
            enabled: true,
            use_mpv_osd: true,
            user_options: vec![
                riina_core::advanced_preferences::MpvOption {
                    name: "vd-lavc-threads".into(),
                    value: "2".into(),
                },
                riina_core::advanced_preferences::MpvOption {
                    name: "sub-font-size".into(),
                    value: "54".into(),
                },
            ],
            ..Default::default()
        },
        ..Default::default()
    };
    crate::preference_store::Writer::new(path.clone(), Preferences::default()).save(&prefs)?;
    let (startup, _) = crate::startup_arguments::StartupArguments::invocation(
        ["--no-stdin", "--mpv-hwdec=no", "--", "--sub-font-size=66"]
            .into_iter()
            .map(Into::into),
    )?;
    let harness =
        Harness::start_with_media(path.clone(), false, startup.players().next().unwrap())?;
    let startup = harness.startup_options.borrow();
    assert_eq!(
        startup.preferred_audio_device.as_deref(),
        Some("wasapi/detached")
    );
    let options = &startup.mpv;
    assert!(options.iter().all(|(name, _)| name != "audio-device"));
    assert_eq!(
        &options[..3],
        &[
            (
                "watch-later-directory".into(),
                path.with_file_name("watch-later")
                    .to_string_lossy()
                    .into_owned()
            ),
            ("save-position-on-quit".into(), "no".into()),
            ("resume-playback".into(), "no".into()),
        ]
    );
    let values = |name: &str| {
        options
            .iter()
            .filter(|(option, _)| option == name)
            .map(|(_, value)| value.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(values("vd-lavc-threads"), ["4", "2"]);
    assert_eq!(
        values("hwdec"),
        [prefs.hardware_decoder.native_value(), "no"]
    );
    assert_eq!(values("sub-font-size"), ["48", "54", "66"]);
    assert_eq!(values("osd-level"), ["1"]);
    assert_eq!(values("stop-screensaver"), ["no"]);
    let controls = &harness.startup_commands;
    assert!(controls.starts_with(&[
        Command::SetVolumeBoost(true),
        Command::SetPauseWhenOpen(true)
    ]));
    assert!(!controls.iter().any(|command| matches!(
        command,
        Command::HardwareDecoding(_) | Command::SubtitleFontSize(_)
    )));
    let observed = Playback {
        subtitle_font_size: Some(66.0),
        ..Default::default()
    };
    harness.publish(observed.clone())?;
    let live = harness.app.global::<riina_ui::PlaybackSubtitleState>();
    assert_eq!(live.get_subtitle_font_size(), 66.0);
    harness.session.save(&harness.app)?;
    let saved_size = || -> Result<f64, Box<dyn std::error::Error>> {
        Ok(crate::preference_load::load(&path)?
            .preferences
            .subtitle_font_size)
    };
    assert_eq!(saved_size()?, 48.0);

    harness
        .app
        .global::<riina_ui::PlayerSidebarActions>()
        .invoke_set_subtitle_font_size(60.0);
    harness.expect(Command::SubtitleFontSize(60.0));
    harness.publish(observed)?;
    harness.session.save(&harness.app)?;
    assert_eq!(saved_size()?, 60.0);
    Ok(())
}
