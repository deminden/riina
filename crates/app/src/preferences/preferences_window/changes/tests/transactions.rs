use super::*;
use crate::player_ui::glue_tests::Harness;
use riina_ui::PlayerPreferences;
use slint::ComponentHandle;

struct Transaction {
    player: Harness,
    window: PreferencesWindow,
    profile: TestPath,
    committed_audio: std::rc::Rc<std::cell::RefCell<Vec<LiveOption>>>,
    committed_connection:
        std::rc::Rc<std::cell::RefCell<Vec<riina_core::network_preferences::LiveConnection>>>,
}

impl Transaction {
    fn new() -> Self {
        Self::with_credentials(CredentialStore {
            open_subtitles: |_| panic!("Unexpected OpenSubtitles credential write"),
            assrt: |_| panic!("Unexpected Assrt credential write"),
        })
    }

    fn with_credentials(credentials: CredentialStore) -> Self {
        i_slint_backend_testing::init_no_event_loop();
        let profile = TestPath::new();
        let initial = Preferences::default();
        crate::preference_store::Writer::new(profile.file.clone(), initial.clone())
            .save(&initial)
            .unwrap();
        let player = Harness::start(profile.file.clone(), false).unwrap();
        let window =
            crate::preferences_window::profile_window::create(&profile.file, &initial, &[], || {
                Ok(0)
            })
            .unwrap();
        refresh(&window, &player.app);
        let committed_audio = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let published = committed_audio.clone();
        let committed_connection = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let published_connection = committed_connection.clone();
        connect_with_credentials(
            &player.app,
            &window,
            player.sender.clone(),
            player.session.preference_model.clone(),
            credentials,
            move |edit| {
                let mut audio = edit.audio.to_vec();
                audio.extend(edit.audio_output);
                published.replace(audio);
                if let Some(connection) = edit.connection {
                    published_connection.borrow_mut().push(connection.live());
                }
            },
        );
        Self {
            player,
            window,
            profile,
            committed_audio,
            committed_connection,
        }
    }

    fn apply(&self) -> Vec<Command> {
        self.window.invoke_settings_changed();
        self.player.engine.commands.try_iter().collect()
    }

    fn bytes(&self) -> Vec<u8> {
        std::fs::read(&self.profile.file).unwrap()
    }

    fn saturate(&self) -> Vec<Command> {
        let queued = std::iter::from_fn(|| {
            self.player
                .sender
                .send(Command::ToggleMute)
                .ok()
                .map(|()| Command::ToggleMute)
        })
        .take(65)
        .collect::<Vec<_>>();
        assert_eq!(queued.len(), 64);
        queued
    }
}

#[test]
fn connection_edit_is_published_after_save_and_restored_after_a_failed_write() {
    use riina_core::network_preferences::{LiveConnection, RtspTransport};
    let transaction = Transaction::new();
    let form = transaction.window.network_settings();
    form.set_network_user_agent("Riina local fixture".into());
    form.set_network_rtsp_transport_index(2);
    assert!(transaction.apply().is_empty());
    let committed = transaction.profile.read().network;
    assert_eq!(committed.user_agent, "Riina local fixture");
    assert_eq!(committed.rtsp_transport, RtspTransport::Udp);
    assert_eq!(
        transaction.committed_connection.borrow().as_slice(),
        &[LiveConnection {
            user_agent: Some(committed.user_agent.clone()),
            rtsp_transport: Some(RtspTransport::Udp),
        }]
    );
    assert!(
        !transaction
            .player
            .app
            .get_status()
            .contains("restarting Riina")
    );

    std::fs::remove_file(&transaction.profile.file).unwrap();
    std::fs::create_dir(&transaction.profile.file).unwrap();
    form.set_network_rtsp_transport_index(3);
    form.set_network_user_agent("Uncommitted".into());
    assert!(transaction.apply().is_empty());
    assert_eq!(transaction.committed_connection.borrow().len(), 1);
    assert_eq!(form.get_network_user_agent(), "Riina local fixture");
    assert_eq!(form.get_network_rtsp_transport_index(), 2);
}

#[test]
fn dedicated_gpu_choice_is_saved_only_when_the_renderer_supports_it() {
    let transaction = Transaction::new();
    let form = transaction.window.global::<crate::VideoSettingsState>();
    assert!(!transaction.profile.read().force_dedicated_gpu);
    form.set_force_dedicated_gpu(true);
    transaction.apply();
    assert!(!transaction.profile.read().force_dedicated_gpu);

    transaction.window.set_force_dedicated_gpu_available(true);
    transaction.apply();
    assert!(transaction.profile.read().force_dedicated_gpu);
    assert!(
        transaction
            .player
            .app
            .get_status()
            .contains("restarting Riina")
    );

    transaction.window.set_force_dedicated_gpu_available(false);
    form.set_force_dedicated_gpu(false);
    transaction.apply();
    assert!(transaction.profile.read().force_dedicated_gpu);
}

#[test]
fn temporary_player_font_survives_other_settings_edits_and_never_becomes_the_default() {
    let transaction = Transaction::new();
    let app = &transaction.player.app;
    let live = app.playback_subtitles();
    let form = transaction.window.subtitle_settings();
    let default_font = transaction.profile.read().subtitle_font;
    live.set_subtitle_font("Temporary face".into());
    refresh(&transaction.window, app);
    assert_eq!(form.get_subtitle_font(), default_font.as_str());

    transaction.window.set_show_chapter_pos(false);
    assert!(
        !transaction
            .apply()
            .iter()
            .any(|command| matches!(command, Command::SubtitleFont(_)))
    );
    assert_eq!(live.get_subtitle_font(), "Temporary face");
    transaction.player.session.save(app).unwrap();
    assert_eq!(transaction.profile.read().subtitle_font, default_font);

    form.set_subtitle_font("New default face".into());
    assert!(
        transaction
            .apply()
            .contains(&Command::SubtitleFont("New default face".into()))
    );
    assert_eq!(transaction.profile.read().subtitle_font, "New default face");
    live.set_subtitle_font("Another temporary face".into());
    transaction.player.session.save(app).unwrap();
    assert_eq!(transaction.profile.read().subtitle_font, "New default face");
}

#[test]
fn appearance_saves_only_the_selected_mode() {
    use riina_core::ThemeMaterial;

    let transaction = Transaction::new();
    let app = &transaction.player.app;
    let appearance = app.appearance();
    for (theme, dark) in [(ThemeMaterial::Light, false), (ThemeMaterial::Dark, true)] {
        transaction.window.set_appearance_index(theme.index());
        assert!(transaction.apply().is_empty());
        assert_eq!(appearance.get_dark_theme(), dark);
        assert_eq!(transaction.profile.read().theme_material, theme);
        transaction.player.session.save(app).unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&transaction.bytes()).unwrap();
        assert_eq!(
            saved["theme_material"],
            serde_json::to_value(theme).unwrap()
        );
        assert!(saved.get("dark").is_none());
    }
}

#[test]
fn subtitle_border_style_reaches_the_decoder_and_rolls_back_an_unsaved_edit() {
    use riina_core::subtitle_controls::BorderStyle;

    let transaction = Transaction::new();
    let form = transaction.window.subtitle_settings();
    let saved = BorderStyle::BackgroundBox;
    form.set_subtitle_border_style_index(saved.index());
    assert_eq!(transaction.apply(), [Command::SubtitleBorderStyle(saved)]);
    assert_eq!(
        transaction.profile.read().subtitle_text_style.border_style,
        saved
    );

    std::fs::remove_file(&transaction.profile.file).unwrap();
    std::fs::create_dir(&transaction.profile.file).unwrap();
    form.set_subtitle_border_style_index(BorderStyle::OpaqueBox.index());
    let commands = transaction.apply();
    assert_eq!(
        commands.first(),
        Some(&Command::SubtitleBorderStyle(BorderStyle::OpaqueBox))
    );
    assert!(commands.contains(&Command::SubtitleBorderStyle(saved)));
    assert_eq!(form.get_subtitle_border_style_index(), saved.index());
}

#[test]
fn audio_edits_reach_the_live_decoder_and_persist_without_a_restart() {
    use riina_core::audio_preferences::{Gapless, ReplayGain, ReplayGainOptions, SpdifCodec};

    let transaction = Transaction::new();
    let form = transaction.window.audio_settings();
    form.set_audio_replay_gain_index(2);
    form.set_audio_replay_gain_preamp_text("-2.5".into());
    form.set_audio_replay_gain_clip(true);
    form.set_audio_replay_gain_fallback_text("-4".into());
    form.set_audio_threads_text("3".into());
    form.set_audio_preferred_languages("ger,eng".into());
    form.set_audio_spdif_eac3(true);
    form.set_audio_gapless_index(2);
    let selected = vec![
        LiveOption::DecoderThreads(3),
        LiveOption::PreferredLanguages("ger,eng".into()),
        LiveOption::Passthrough(vec![SpdifCodec::Eac3]),
        LiveOption::ReplayGain(ReplayGainOptions {
            mode: ReplayGain::Album,
            preamp: -2.5,
            clip: true,
            fallback: -4.0,
        }),
        LiveOption::Gapless(Gapless::Strong),
    ];
    assert_eq!(
        transaction.apply(),
        [Command::SetAudioOptions(selected.clone())]
    );
    assert_eq!(*transaction.committed_audio.borrow(), selected);
    assert_eq!(
        transaction
            .profile
            .read()
            .audio
            .live_changes(&Preferences::default().audio),
        selected
    );
    assert!(!transaction.player.app.get_status().contains("restart"));
    assert!(transaction.apply().is_empty());
}

#[test]
fn preferred_device_is_published_only_after_commit_and_ignores_catalog_refreshes() {
    use riina_core::audio_preferences::{Driver, OutputDevice};

    let transaction = Transaction::new();
    let device = OutputDevice {
        name: format!("{}/output", Driver::platform_default().native_value()),
        description: "Fixture speakers".into(),
    };
    let previous = transaction.profile.read().audio.preferred_device();
    crate::audio_preferences::install_devices(
        &transaction.window,
        &previous,
        std::slice::from_ref(&device),
    );
    let form = transaction.window.audio_settings();
    form.set_audio_device_index(1);
    assert!(transaction.apply().is_empty());
    assert_eq!(
        *transaction.committed_audio.borrow(),
        [LiveOption::PreferredDevice(device.clone())]
    );
    assert_eq!(transaction.profile.read().audio.preferred_device(), device);
    assert!(!transaction.player.app.get_status().contains("restart"));

    crate::audio_preferences::refresh_devices(&transaction.window, &[]);
    assert_eq!(form.get_audio_device_index(), 1);
    assert_eq!(transaction.profile.read().audio.preferred_device(), device);
    transaction.window.set_thumbnail_preview_enabled(false);
    assert!(transaction.apply().is_empty());
    assert_eq!(transaction.profile.read().audio.preferred_device(), device);
    assert!(transaction.committed_audio.borrow().is_empty());

    form.set_audio_device_index(0);
    std::fs::remove_file(&transaction.profile.file).unwrap();
    std::fs::create_dir(&transaction.profile.file).unwrap();
    assert!(transaction.apply().is_empty());
    assert_eq!(form.get_audio_device_index(), 1);
    assert!(transaction.committed_audio.borrow().is_empty());
}

#[test]
fn audio_save_failure_restores_the_changed_options_and_form() {
    use riina_core::audio_preferences::{Gapless, ReplayGain, ReplayGainOptions};

    let transaction = Transaction::new();
    let previous = transaction.profile.read().audio.replay_gain_options();
    let form = transaction.window.audio_settings();
    form.set_audio_replay_gain_index(1);
    form.set_audio_gapless_index(0);
    std::fs::remove_file(&transaction.profile.file).unwrap();
    std::fs::create_dir(&transaction.profile.file).unwrap();

    assert_eq!(
        transaction.apply(),
        [
            Command::SetAudioOptions(vec![
                LiveOption::ReplayGain(ReplayGainOptions {
                    mode: ReplayGain::Track,
                    ..previous
                }),
                LiveOption::Gapless(Gapless::Disabled),
            ]),
            Command::SetAudioOptions(vec![
                LiveOption::ReplayGain(previous),
                LiveOption::Gapless(Gapless::Weak),
            ]),
        ]
    );
    assert_eq!(form.get_audio_replay_gain_index(), 0);
    assert_eq!(form.get_audio_gapless_index(), 1);
    assert!(transaction.committed_audio.borrow().is_empty());
    assert!(transaction.profile.file.is_dir());
}

macro_rules! checkbox_cases {
    ($($test:ident => $([$form:ty])? $window_get:ident, $window_set:ident,
      $([$projected:ty])? $app_get:ident, $saved:expr;)+) => {
        $(
            #[test]
            fn $test() {
                let transaction = Transaction::new();
                let form = &transaction.window;
                $(let form = form.global::<$form>();)?
                let target = !form.$window_get();
                form.$window_set(target);
                assert!(transaction.apply().is_empty());
                assert_eq!(($saved)(&transaction.profile.read()), target);
                let projected = &transaction.player.app;
                $(let projected = projected.global::<$projected>();)?
                assert_eq!(projected.$app_get(), target);
            }
        )+
    };
}

checkbox_cases! {
    fullscreen_intent_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_fullscreen_when_open, set_fullscreen_when_open, [PlayerPreferences] get_fullscreen_when_open,
        |p: &Preferences| p.fullscreen_when_open;
    fullscreen_entry_resume_policy_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_play_when_entering_fullscreen, set_play_when_entering_fullscreen,
        [PlayerPreferences] get_play_when_entering_fullscreen, |p: &Preferences| p.play_when_entering_fullscreen;
    fullscreen_exit_pause_policy_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_pause_when_leaving_fullscreen, set_pause_when_leaving_fullscreen,
        [PlayerPreferences] get_pause_when_leaving_fullscreen, |p: &Preferences| p.pause_when_leaving_fullscreen;
    blackout_preference_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_black_out_other_monitors, set_black_out_other_monitors,
        [PlayerPreferences] get_black_out_other_monitors, |p: &Preferences| p.black_out_other_monitors;
    legacy_fullscreen_selection_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_use_legacy_fullscreen, set_use_legacy_fullscreen,
        [PlayerPreferences] get_use_legacy_fullscreen, |p: &Preferences| p.use_legacy_fullscreen;
    inactive_pause_policy_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_pause_when_inactive, set_pause_when_inactive,
        [PlayerPreferences] get_pause_when_inactive, |p: &Preferences| p.pause_when_inactive;
    minimized_pause_policy_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_pause_when_minimized, set_pause_when_minimized,
        [PlayerPreferences] get_pause_when_minimized, |p: &Preferences| p.pause_when_minimized;
    sleep_pause_policy_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_pause_when_goes_to_sleep, set_pause_when_goes_to_sleep,
        [PlayerPreferences] get_pause_when_goes_to_sleep, |p: &Preferences| p.pause_when_goes_to_sleep;
    quitting_last_player_policy_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_quit_when_no_opened_window, set_quit_when_no_opened_window,
        [PlayerPreferences] get_quit_when_no_opened_window, |p: &Preferences| p.quit_when_no_opened_window;
    recent_files_policy_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_record_recent_files, set_record_recent_files,
        [PlayerPreferences] get_record_recent_files, |p: &Preferences| p.record_recent_files;
    open_menu_tracking_policy_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_track_all_files_in_recent_open_menu, set_track_all_files_in_recent_open_menu,
        [PlayerPreferences] get_track_all_files_in_recent_open_menu,
        |p: &Preferences| p.track_all_files_in_recent_open_menu;
    playlist_auto_add_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_playlist_auto_add, set_playlist_auto_add, [PlayerPreferences] get_playlist_auto_add,
        |p: &Preferences| p.playlist_auto_add;
    playlist_metadata_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_playlist_show_metadata, set_playlist_show_metadata, [PlayerPreferences] get_playlist_show_metadata,
        |p: &Preferences| p.playlist_show_metadata;
    music_playlist_metadata_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_playlist_show_metadata_in_music_mode, set_playlist_show_metadata_in_music_mode,
        [PlayerPreferences] get_playlist_show_metadata_in_music_mode,
        |p: &Preferences| p.playlist_show_metadata_in_music_mode;
    repeat_policy_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_auto_repeat, set_auto_repeat, [PlayerPreferences] get_auto_repeat, |p: &Preferences| p.auto_repeat;
    chapter_markers_persist_and_project =>
        get_show_chapter_pos, set_show_chapter_pos, [PlayerPreferences] get_show_chapter_pos,
        |p: &Preferences| p.show_chapter_pos;
    animation_preference_persists_and_projects =>
        get_disable_animations, set_disable_animations, [PlayerPreferences] get_disable_animations,
        |p: &Preferences| p.disable_animations;
    always_show_on_top_icon_persists_and_projects =>
        get_always_show_on_top_icon, set_always_show_on_top_icon,
        [riina_ui::PlayerLayoutState] get_always_show_on_top_icon,
        |p: &Preferences| p.always_show_on_top_icon;
    osd_enabled_persists_and_projects =>
        get_osd_enabled, set_osd_enabled, [PlayerPreferences] get_osd_enabled, |p: &Preferences| p.enable_osd;
    osd_pause_suppression_persists_and_projects =>
        get_disable_osd_pause_resume, set_disable_osd_pause_resume, [PlayerPreferences] get_disable_osd_pause_resume,
        |p: &Preferences| p.disable_osd_pause_resume;
    thumbnails_enabled_persists_and_projects =>
        get_thumbnail_preview_enabled, set_thumbnail_preview_enabled, [PlayerPreferences] get_thumbnail_preview_enabled,
        |p: &Preferences| p.thumbnail_preview.enabled;
    remote_thumbnail_policy_persists_and_projects =>
        get_thumbnail_remote_enabled, set_thumbnail_remote_enabled, [PlayerPreferences] get_thumbnail_remote_enabled,
        |p: &Preferences| p.thumbnail_preview.enable_for_remote_files;
    pip_pause_policy_persists_and_projects =>
        get_pip_pause_when_entering, set_pip_pause_when_entering, [PlayerPreferences] get_pip_pause_when_entering,
        |p: &Preferences| p.picture_in_picture.pause_when_entering;
    pip_minimize_policy_persists_and_projects =>
        get_pip_toggle_by_minimizing, set_pip_toggle_by_minimizing, [PlayerPreferences] get_pip_toggle_by_minimizing,
        |p: &Preferences| p.picture_in_picture.toggle_by_minimizing;
    floating_window_policy_persists_and_projects =>
        get_always_float_on_top, set_always_float_on_top, [PlayerPreferences] get_always_float_on_top,
        |p: &Preferences| p.always_float_on_top;
    screenshot_preview_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_show_preview, set_show_preview, [PlayerPreferences] get_screenshot_show_preview,
        |p: &Preferences| p.screenshot.show_preview;
    screenshot_subtitle_policy_persists_and_projects =>
        [riina_ui::GeneralSettingsState]
        get_include_subtitles, set_include_subtitles, [PlayerPreferences] get_screenshot_include_subtitles,
        |p: &Preferences| p.screenshot.include_subtitles;
}

macro_rules! invalid_values {
    ($($test:ident => $([$form:ty])? $get:ident, $set:ident, $value:expr;)+) => {
        $(
            #[test]
            fn $test() {
                let transaction = Transaction::new();
                let before = transaction.bytes();
                let form = &transaction.window;
                $(let form = form.global::<$form>();)?
                let original = form.$get();
                form.$set($value);
                assert!(transaction.apply().is_empty());
                assert_eq!(transaction.bytes(), before);
                assert_eq!(form.$get(), original);
            }
        )+
    };
}

invalid_values! {
    invalid_repeat_choice_leaves_settings_untouched =>
        [riina_ui::GeneralSettingsState]
        get_default_repeat_mode_index, set_default_repeat_mode_index, -1;
    invalid_appearance_leaves_settings_untouched =>
        get_appearance_index, set_appearance_index, -1;
    invalid_thumbnail_cache_leaves_settings_untouched =>
        get_thumbnail_cache_size_text, set_thumbnail_cache_size_text, "abc".into();
    invalid_thumbnail_width_leaves_settings_untouched =>
        get_thumbnail_width_text, set_thumbnail_width_text, "abc".into();
    invalid_osd_timeout_leaves_settings_untouched =>
        get_osd_timeout_text, set_osd_timeout_text, "abc".into();
    invalid_osd_text_size_leaves_settings_untouched =>
        get_osd_text_size_text, set_osd_text_size_text, "abc".into();
    invalid_pip_behavior_leaves_settings_untouched =>
        get_pip_window_behavior_index, set_pip_window_behavior_index, -1;
    invalid_resize_timing_leaves_settings_untouched =>
        [crate::WindowSizingSettings]
        get_window_resize_timing_index, set_window_resize_timing_index, -1;
    invalid_resize_option_leaves_settings_untouched =>
        [crate::WindowSizingSettings]
        get_window_resize_option_index, set_window_resize_option_index, -1;
    invalid_decoder_leaves_settings_untouched =>
        get_hardware_decoder_index, set_hardware_decoder_index, -1;
    invalid_decoder_thread_count_leaves_settings_untouched =>
        get_video_threads_text, set_video_threads_text, "-1".into();
    invalid_subtitle_font_size_leaves_settings_untouched =>
        [crate::SubtitleSettingsState]
        get_subtitle_font_size_text, set_subtitle_font_size_text, "abc".into();
    invalid_network_cache_size_leaves_settings_untouched =>
        [crate::NetworkSettingsState]
        get_network_cache_size_kib_text, set_network_cache_size_kib_text, "153600.5".into();
    invalid_network_prefetch_leaves_settings_untouched =>
        [crate::NetworkSettingsState]
        get_network_cache_prefetch_secs_text, set_network_cache_prefetch_secs_text, "36000.5".into();
}

#[test]
fn cache_steps_preserve_fractional_wait_and_exact_whole_values() {
    use crate::NetworkCacheField;
    use riina_core::network_preferences::{Cache, MAX_CACHE_BUFFER_KIB, MAX_CACHE_PREFETCH_SECS};

    let transaction = Transaction::new();
    let window = &transaction.window;
    crate::network_cache_preferences::connect_steps(window);
    let form = window.network_settings();
    form.set_network_cache_pause_wait_text("1.5".into());
    form.set_network_cache_prefetch_secs_text((MAX_CACHE_PREFETCH_SECS - 1).to_string().into());
    form.set_network_cache_size_kib_text("0".into());
    transaction.apply();
    window.invoke_step_network_cache(NetworkCacheField::Wait, 1);
    window.invoke_step_network_cache(NetworkCacheField::Prefetch, 1);
    window.invoke_step_network_cache(NetworkCacheField::Size, -1);
    window.invoke_step_network_cache(NetworkCacheField::Size, 1);
    let cache = transaction.profile.read().network_cache;
    assert_eq!(
        cache,
        Cache {
            pause_wait_secs: 2.5,
            prefetch_secs: MAX_CACHE_PREFETCH_SECS,
            buffer_size_kib: 1,
            ..Cache::default()
        }
    );
    let commands = transaction
        .player
        .engine
        .commands
        .try_iter()
        .collect::<Vec<_>>();
    assert_eq!(commands.len(), 3);
    assert!(
        matches!(commands.last(), Some(Command::NetworkCache(edit)) if edit.buffer_size_kib == Some(1))
    );

    form.set_network_cache_size_kib_text(MAX_CACHE_BUFFER_KIB.to_string().into());
    form.set_network_cache_enabled(false);
    form.set_network_show_seeking_throbber(false);
    transaction.apply();
    let before = transaction.bytes();
    window.invoke_step_network_cache(NetworkCacheField::Size, -1);
    assert_eq!(transaction.bytes(), before);
    let cache = transaction.profile.read().network_cache;
    assert!(!cache.enabled);
    assert!(!cache.show_seeking_throbber);
    assert_eq!(cache.buffer_size_kib, MAX_CACHE_BUFFER_KIB);
}

#[test]
fn volume_boost_updates_the_engine_once() {
    let transaction = Transaction::new();
    transaction.window.set_volume_boost(true);
    assert_eq!(transaction.apply(), [Command::SetVolumeBoost(true),]);
    assert!(transaction.profile.read().volume_boost);
    assert!(
        transaction
            .player
            .app
            .player_preferences()
            .get_volume_boost()
    );
}

#[test]
fn pause_when_open_callback_observes_the_persisted_edit_and_fires_once() {
    let transaction = Transaction::new();
    let path = transaction.profile.file.clone();
    let observed = std::rc::Rc::new(std::cell::Cell::new(0));
    let calls = observed.clone();
    transaction
        .player
        .app
        .on_pause_when_open_changed(move |enabled| {
            let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(saved.pause_when_open, enabled);
            calls.set(calls.get() + 1);
        });
    transaction
        .window
        .general_settings()
        .set_pause_when_open(true);
    assert!(transaction.apply().is_empty());
    assert!(
        transaction
            .player
            .app
            .player_preferences()
            .get_pause_when_open()
    );
    assert_eq!(observed.get(), 1);
    assert!(transaction.apply().is_empty());
    assert_eq!(observed.get(), 1);
}

#[test]
fn resume_policy_sends_its_command_only_when_changed() {
    let transaction = Transaction::new();
    let target = !transaction
        .window
        .general_settings()
        .get_resume_last_position();
    transaction
        .window
        .general_settings()
        .set_resume_last_position(target);
    assert_eq!(
        transaction.apply(),
        [Command::SetResumeLastPosition(target)]
    );
    assert_eq!(transaction.profile.read().resume_last_position, target);
    assert_eq!(
        transaction
            .player
            .app
            .player_preferences()
            .get_resume_last_position(),
        target
    );
    assert!(transaction.apply().is_empty());
}

#[test]
fn record_history_callback_fires_after_the_file_changes_and_only_once() {
    let transaction = Transaction::new();
    let path = transaction.profile.file.clone();
    let observed = std::rc::Rc::new(std::cell::Cell::new(0));
    let calls = observed.clone();
    transaction
        .player
        .app
        .on_record_playback_history_changed(move |enabled| {
            let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(saved.record_playback_history, enabled);
            calls.set(calls.get() + 1);
        });
    transaction
        .window
        .general_settings()
        .set_record_playback_history(false);
    assert!(transaction.apply().is_empty());
    assert!(
        !transaction
            .player
            .app
            .player_preferences()
            .get_record_playback_history()
    );
    assert_eq!(observed.get(), 1);
    assert!(transaction.apply().is_empty());
    assert_eq!(observed.get(), 1);
}

#[test]
fn advanced_edits_report_that_the_player_must_restart() {
    let transaction = Transaction::new();
    transaction
        .window
        .advanced_settings()
        .set_advanced_enabled(true);
    assert!(transaction.apply().is_empty());
    assert!(transaction.profile.read().advanced.enabled);
    assert_eq!(
        transaction.player.app.get_status(),
        "Advanced settings apply after restarting Riina"
    );
}

#[test]
fn audio_driver_edits_follow_the_platform_live_setting() {
    use riina_core::audio_preferences::Driver;

    let transaction = Transaction::new();
    let (index, selected) = Driver::choices_for_current_platform()
        .iter()
        .enumerate()
        .find(|(_, driver)| **driver != Driver::platform_default())
        .unwrap();
    transaction
        .window
        .audio_settings()
        .set_audio_driver_index(index as i32);
    assert!(transaction.apply().is_empty());
    assert_eq!(&transaction.profile.read().audio.driver, selected);
    if selected.applies_live() {
        let preferred_device = transaction.profile.read().audio.preferred_device();
        assert_eq!(
            *transaction.committed_audio.borrow(),
            [LiveOption::OutputDriver {
                driver: *selected,
                preferred_device,
            }]
        );
        assert!(!transaction.player.app.get_status().contains("restart"));
    } else {
        assert!(transaction.committed_audio.borrow().is_empty());
        assert_eq!(
            transaction.player.app.get_status(),
            "Audio engine preferences apply after restarting Riina"
        );
    }
}

#[test]
fn rejected_volume_boost_restores_the_setting_without_writing() {
    let transaction = Transaction::new();
    let before = transaction.bytes();
    let queued = transaction.saturate();
    transaction.window.set_volume_boost(true);
    assert_eq!(transaction.apply(), queued);
    assert_eq!(transaction.bytes(), before);
    assert!(!transaction.window.get_volume_boost());
    assert!(
        !transaction
            .player
            .app
            .player_preferences()
            .get_volume_boost()
    );
}

#[test]
fn app_only_settings_commit_when_the_decoder_queue_is_full() {
    use riina_core::subtitle_controls::AutoLoadMode;

    let transaction = Transaction::new();
    let queued = transaction.saturate();
    transaction
        .window
        .general_settings()
        .set_fullscreen_when_open(true);
    transaction
        .window
        .subtitle_settings()
        .set_subtitle_auto_load_mode_index(AutoLoadMode::Disabled.index());
    assert_eq!(transaction.apply(), queued);
    let saved = transaction.profile.read();
    assert!(saved.fullscreen_when_open);
    assert_eq!(saved.subtitle_auto_load.mode, AutoLoadMode::Disabled);
    let preferences = transaction.player.app.player_preferences();
    assert!(preferences.get_fullscreen_when_open());
    assert_eq!(
        preferences.get_subtitle_auto_load_mode_index(),
        AutoLoadMode::Disabled.index()
    );
    assert!(transaction.apply().is_empty());
}

#[test]
fn temporary_encoding_is_preserved_when_opening_settings_and_saving_other_edits() {
    let transaction = Transaction::new();
    let app = &transaction.player.app;
    let playback = app.playback_subtitles();
    let form = transaction.window.subtitle_settings();
    app.menu_actions()
        .invoke_set_subtitle_encoding("SHIFT-JIS".into());
    assert_eq!(
        transaction
            .player
            .engine
            .commands
            .try_iter()
            .collect::<Vec<_>>(),
        [Command::SubtitleEncoding("SHIFT-JIS".into())]
    );
    assert_eq!(playback.get_subtitle_encoding(), "SHIFT-JIS");
    refresh(&transaction.window, app);
    assert_eq!(form.get_subtitle_encoding_index(), 0);

    form.set_subtitle_preferred_languages_text("ja".into());
    assert_eq!(
        transaction.apply(),
        [Command::SubtitlePreferredLanguages("ja".into())]
    );
    assert_eq!(
        transaction.profile.read().subtitle_other.default_encoding,
        "auto"
    );
    assert_eq!(playback.get_subtitle_encoding(), "SHIFT-JIS");

    form.set_default_encoding_selected(true);
    assert_eq!(
        transaction.apply(),
        [Command::SubtitleEncoding("auto".into())]
    );
    form.set_default_encoding_selected(false);
    assert_eq!(playback.get_subtitle_encoding(), "auto");
    assert_eq!(
        transaction.profile.read().subtitle_other.default_encoding,
        "auto"
    );
    assert!(transaction.apply().is_empty());
}

#[test]
fn a_failed_save_restores_the_encoding_and_keeps_subtitle_discovery_unchanged() {
    use riina_core::subtitle_controls::{AutoLoadMode, SUBTITLE_ENCODING_CHOICES};

    let transaction = Transaction::new();
    let previous = transaction.profile.read();
    let form = transaction.window.subtitle_settings();
    let playback = transaction.player.app.playback_subtitles();
    playback.set_subtitle_encoding("SHIFT-JIS".into());
    let encoding_index = SUBTITLE_ENCODING_CHOICES
        .iter()
        .position(|(_, code)| *code == "UTF-8")
        .unwrap() as i32;
    let edit = || {
        form.set_subtitle_encoding_index(encoding_index);
        form.set_subtitle_auto_load_mode_index(AutoLoadMode::Disabled.index());
    };
    let path = &transaction.profile.file;
    std::fs::remove_file(path).unwrap();
    std::fs::create_dir(path).unwrap();
    edit();
    assert_eq!(
        transaction.apply(),
        [
            Command::SubtitleEncoding("UTF-8".into()),
            Command::SubtitleEncoding("SHIFT-JIS".into()),
        ]
    );
    assert_eq!(playback.get_subtitle_encoding(), "SHIFT-JIS");
    assert_eq!(form.get_subtitle_encoding_index(), 0);
    assert_eq!(
        form.get_subtitle_auto_load_mode_index(),
        previous.subtitle_auto_load.mode.index()
    );
    assert_eq!(
        crate::subtitle_auto_load_preferences::current_player(&transaction.player.app).unwrap(),
        previous.subtitle_auto_load
    );
    std::fs::remove_dir(path).unwrap();
    edit();
    assert_eq!(
        transaction.apply(),
        [Command::SubtitleEncoding("UTF-8".into())]
    );
    let saved = transaction.profile.read();
    assert_eq!(saved.subtitle_other.default_encoding, "UTF-8");
    assert_eq!(playback.get_subtitle_encoding(), "UTF-8");
    assert_eq!(saved.subtitle_auto_load.mode, AutoLoadMode::Disabled);
}

#[test]
fn music_mode_callback_reads_the_updated_preference_file() {
    let transaction = Transaction::new();
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::ZERO);
    let path = transaction.profile.file.clone();
    let observed = std::rc::Rc::new(std::cell::Cell::new(None));
    let value = observed.clone();
    transaction
        .player
        .app
        .on_auto_switch_music_mode_changed(move |enabled| {
            let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(saved.auto_switch_to_music_mode, enabled);
            value.set(Some(enabled));
        });
    let target = !transaction
        .window
        .general_settings()
        .get_auto_switch_to_music_mode();
    transaction
        .window
        .general_settings()
        .set_auto_switch_to_music_mode(target);
    assert!(transaction.apply().is_empty());
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::ZERO);
    assert_eq!(observed.get(), Some(target));
}

#[test]
fn opensubtitles_storage_failure_keeps_the_prior_key_and_omits_secrets_from_json() {
    let transaction = Transaction::with_credentials(CredentialStore {
        open_subtitles: |key| {
            assert_eq!(key, "candidate-api-key");
            Err("credential store rejected the key".into())
        },
        assrt: |_| panic!("Unexpected Assrt credential write"),
    });
    let app = &transaction.player.app;
    app.player_preferences()
        .set_open_subtitles_api_key("existing-api-key".into());
    transaction
        .window
        .subtitle_settings()
        .set_open_subtitles_api_key("candidate-api-key".into());
    assert!(transaction.apply().is_empty());
    assert_eq!(
        app.player_preferences().get_open_subtitles_api_key(),
        "existing-api-key"
    );
    assert_eq!(
        transaction
            .window
            .subtitle_settings()
            .get_open_subtitles_api_key(),
        "existing-api-key"
    );
    assert_eq!(app.get_status(), "credential store rejected the key");
    let recorded = transaction.player.session.preference_model.snapshot();
    assert_eq!(recorded.online_subtitles.api_key, "existing-api-key");
    assert!(
        transaction
            .profile
            .read()
            .online_subtitles
            .api_key
            .is_empty()
    );
}

#[test]
fn assrt_storage_failure_keeps_the_prior_token_and_omits_secrets_from_json() {
    let transaction = Transaction::with_credentials(CredentialStore {
        open_subtitles: |_| panic!("Unexpected OpenSubtitles credential write"),
        assrt: |token| {
            assert_eq!(token, "candidate-assrt-token");
            Err("credential store rejected the token".into())
        },
    });
    let app = &transaction.player.app;
    app.player_preferences()
        .set_assrt_token("existing-assrt-token".into());
    transaction
        .window
        .subtitle_settings()
        .set_assrt_token("candidate-assrt-token".into());
    assert!(transaction.apply().is_empty());
    assert_eq!(
        app.player_preferences().get_assrt_token(),
        "existing-assrt-token"
    );
    assert_eq!(
        transaction.window.subtitle_settings().get_assrt_token(),
        "existing-assrt-token"
    );
    assert_eq!(app.get_status(), "credential store rejected the token");
    let recorded = transaction.player.session.preference_model.snapshot();
    assert_eq!(
        recorded.online_subtitles.assrt_token,
        "existing-assrt-token"
    );
    assert!(
        transaction
            .profile
            .read()
            .online_subtitles
            .assrt_token
            .is_empty()
    );
}

#[test]
fn valid_video_thread_count_reaches_the_engine_and_file_once() {
    let transaction = Transaction::new();
    transaction.window.set_video_threads_text("3".into());
    assert_eq!(transaction.apply(), [Command::VideoThreads(3)]);
    assert_eq!(transaction.profile.read().video_threads, 3);
    assert!(transaction.apply().is_empty());
}

#[test]
fn cache_edits_apply_only_the_saved_cache_policy() {
    let transaction = Transaction::new();
    let enabled = !transaction
        .window
        .network_settings()
        .get_network_cache_enabled();
    transaction
        .window
        .network_settings()
        .set_network_cache_enabled(enabled);
    let commands = transaction.apply();
    let saved = transaction.profile.read();
    assert_eq!(saved.network_cache.enabled, enabled);
    assert_eq!(
        transaction
            .player
            .app
            .player_preferences()
            .get_network_cache_enabled(),
        enabled
    );
    let edit = riina_core::network_preferences::LiveCache {
        enabled: Some(enabled),
        ..Default::default()
    };
    assert_eq!(commands, [Command::NetworkCache(edit)]);
}

#[test]
fn enabled_online_media_plugin_keeps_the_saved_extractor_choice() {
    use riina_core::network_preferences::OnlineVideos;

    let transaction = Transaction::new();
    let player = transaction.player.app.player_preferences();
    player.set_network_ytdl_plugin_active(true);
    let form = transaction.window.network_settings();
    form.set_network_ytdl_plugin_active(true);
    form.set_network_ytdl_enabled(false);
    assert!(transaction.apply().is_empty());
    form.set_network_ytdl_enabled(true);
    form.set_network_ytdl_raw_options("format=best".into());
    let saved = OnlineVideos {
        raw_options: "format=best".into(),
        ..OnlineVideos::default()
    };
    assert_eq!(
        transaction.apply(),
        [Command::NetworkOnlineVideos(OnlineVideos {
            enabled: false,
            ..saved.clone()
        })],
    );
    assert_eq!(transaction.profile.read().network_online_videos, saved);
    assert!(player.get_network_ytdl_enabled());
}

#[test]
fn changing_the_online_video_search_folder_applies_at_startup() {
    let transaction = Transaction::new();
    let form = transaction.window.network_settings();
    form.set_network_ytdl_search_path("local helpers".into());
    assert!(transaction.apply().is_empty());
    assert_eq!(
        transaction.profile.read().network_online_videos.search_path,
        "local helpers"
    );
    assert!(
        transaction
            .player
            .app
            .get_status()
            .contains("custom youtube-dl path applies after restarting Riina")
    );
}

#[test]
fn stream_indicator_edits_apply_without_reconfiguring_the_playback_cache() {
    let transaction = Transaction::new();
    let network = transaction.window.network_settings();
    network.set_network_show_buffering_throbber(false);
    network.set_network_show_seeking_throbber(false);
    assert!(transaction.apply().is_empty());
    let saved = transaction.profile.read();
    assert!(!saved.network_cache.show_buffering_throbber);
    assert!(!saved.network_cache.show_seeking_throbber);
    let player = transaction.player.app.player_preferences();
    assert!(!player.get_network_show_buffering_throbber());
    assert!(!player.get_network_show_seeking_throbber());
}

#[test]
fn mixed_invalid_edit_reverses_the_live_volume_command_before_returning() {
    let transaction = Transaction::new();
    let before = transaction.bytes();
    transaction.window.set_volume_boost(true);
    transaction
        .window
        .subtitle_settings()
        .set_subtitle_font_size_text("abc".into());
    assert_eq!(
        transaction.apply(),
        [
            Command::SetVolumeBoost(true),
            Command::SetVolumeBoost(false)
        ]
    );
    assert_eq!(transaction.bytes(), before);
    assert!(
        !transaction
            .player
            .app
            .player_preferences()
            .get_volume_boost()
    );
    assert!(!transaction.window.get_volume_boost());
}

#[test]
fn an_invalid_launch_action_cannot_trigger_a_live_decoder_edit() {
    let transaction = Transaction::new();
    let before = transaction.bytes();
    transaction.window.set_volume_boost(true);
    let general = transaction.window.general_settings();
    general.set_launch_action_index(-1);

    assert!(transaction.apply().is_empty());
    assert_eq!(transaction.bytes(), before);
    assert_eq!(
        general.get_launch_action_index(),
        Preferences::default().action_after_launch.index()
    );
    assert!(!transaction.window.get_volume_boost());
}

#[test]
fn screenshot_settings_select_avif_and_preserve_the_custom_template() {
    use riina_core::screenshot::Format;

    let transaction = Transaction::new();
    let app = &transaction.player.app;
    let mut screenshot = crate::screenshot_preferences::current(app).unwrap();
    screenshot.encoding.template = "%F-%P".into();
    crate::screenshot_preferences::install(app, &screenshot);
    refresh(&transaction.window, app);
    let general = transaction.window.general_settings();
    assert_eq!(general.get_format_index(), 4);
    general.set_format_index(0);
    general.set_save_to_file(false);
    general.set_copy_to_clipboard(true);
    general.set_show_preview(false);

    assert!(transaction.apply().is_empty());
    screenshot.encoding.format = Format::Avif;
    screenshot.destinations.save_to_file = false;
    screenshot.destinations.copy_to_clipboard = true;
    screenshot.show_preview = false;
    assert_eq!(transaction.profile.read().screenshot, screenshot);
    assert_eq!(
        crate::screenshot_preferences::current(app).unwrap(),
        screenshot
    );
    refresh(&transaction.window, app);
    assert_eq!(general.get_format_index(), 0);
}

#[test]
fn saving_a_session_retains_committed_preferences_without_storing_startup_volume() {
    let transaction = Transaction::new();
    transaction
        .window
        .audio_settings()
        .set_audio_threads_text("3".into());
    transaction.window.set_thumbnail_preview_enabled(false);
    assert_eq!(
        transaction.apply(),
        [Command::SetAudioOptions(vec![LiveOption::DecoderThreads(
            3
        )])]
    );
    transaction.player.app.playback_audio().set_volume(72.0);
    transaction
        .player
        .session
        .save(&transaction.player.app)
        .unwrap();
    let saved = transaction.profile.read();
    assert_eq!(saved.audio.audio_threads, 3);
    assert!(!saved.thumbnail_preview.enabled);
    assert_eq!(saved.volume, Preferences::default().volume);
}

#[test]
fn a_session_save_keeps_a_different_writer_s_newer_engine_settings() {
    let transaction = Transaction::new();
    let baseline = transaction.profile.read();
    let writer =
        crate::preference_store::Writer::new(transaction.profile.file.clone(), baseline.clone());
    let mut foreign = baseline;
    foreign.audio.audio_threads = 5;
    foreign.volume = 56.0;
    writer.save(&foreign).unwrap();
    transaction.player.app.playback_audio().set_volume(65.0);
    transaction
        .player
        .session
        .save(&transaction.player.app)
        .unwrap();
    let saved = transaction.profile.read();
    assert_eq!(saved.audio.audio_threads, 5);
    assert_eq!(saved.volume, 56.0);
}

#[test]
fn session_save_captures_controls_edited_directly_in_the_player() {
    let transaction = Transaction::new();
    let app = &transaction.player.app;
    app.music_mode_state().set_music_mode_show_album_art(false);
    app.music_mode_state().set_music_mode_show_playlist(true);
    app.layout_state().set_control_bar_position_horizontal(0.25);
    app.sidebar_state().set_trailing_sidebar_width(320.0);
    app.player_preferences()
        .set_subtitle_font_size_preference(38.0);
    transaction.player.session.save(app).unwrap();
    let saved = transaction.profile.read();
    // Session saves must leave explicit Music Mode profile choices alone.
    assert!(saved.music_mode_show_album_art);
    assert!(!saved.music_mode_show_playlist);
    assert_eq!(saved.control_bar_position_horizontal, 0.25);
    assert_eq!(saved.trailing_sidebar_width, 320);
    assert_eq!(saved.subtitle_font_size, 38.0);
}

/// Every numeric field of Settings, by its getter and setter.
macro_rules! for_each_number {
    ($window:expr, $check:expr; $($([$global:ident])? $get:ident, $set:ident;)*) => {$({
        let read = || $window$(.global::<riina_ui::$global>())?.$get();
        let write = |text: &str| $window$(.global::<riina_ui::$global>())?.$set(text.into());
        $check(stringify!($get), &read, &write);
    })*};
}

#[test]
fn a_refused_number_is_explained_and_does_not_block_later_edits() {
    let transaction = Transaction::new();
    let window = &transaction.window;
    window.invoke_settings_changed();
    let refused = std::cell::Cell::new(0);
    let check = |name: &str, read: &dyn Fn() -> slint::SharedString, write: &dyn Fn(&str)| {
        let before = read();
        write("abc");
        window.invoke_settings_changed();
        // A field whose feature is off keeps its draft without refusing the rest.
        if window.get_profile_status().is_empty() {
            write(&before);
            return;
        }
        refused.set(refused.get() + 1);
        assert_eq!(read(), before, "{name} keeps text that cannot be saved");
        let disabled = !window.get_disable_animations();
        window.set_disable_animations(disabled);
        window.invoke_settings_changed();
        assert_eq!(window.get_profile_status(), "", "{name} blocks other edits");
        assert_eq!(
            transaction.profile.read().disable_animations,
            disabled,
            "{name}"
        );
    };
    for_each_number!(window, check;
        get_control_auto_hide_timeout_text, set_control_auto_hide_timeout_text;
        get_osd_timeout_text, set_osd_timeout_text;
        get_osd_text_size_text, set_osd_text_size_text;
        get_thumbnail_cache_size_text, set_thumbnail_cache_size_text;
        get_thumbnail_width_text, set_thumbnail_width_text;
        [AudioSettingsState] get_audio_threads_text, set_audio_threads_text;
        [AudioSettingsState] get_audio_initial_volume_text, set_audio_initial_volume_text;
        [AudioSettingsState] get_audio_replay_gain_preamp_text, set_audio_replay_gain_preamp_text;
        [AudioSettingsState] get_audio_replay_gain_fallback_text, set_audio_replay_gain_fallback_text;
        [NetworkSettingsState] get_network_cache_pause_wait_text, set_network_cache_pause_wait_text;
        [NetworkSettingsState] get_network_cache_prefetch_secs_text, set_network_cache_prefetch_secs_text;
        [NetworkSettingsState] get_network_cache_size_kib_text, set_network_cache_size_kib_text;
        [SubtitleSettingsState] get_subtitle_position_text, set_subtitle_position_text;
        [SubtitleSettingsState] get_subtitle_margin_x_text, set_subtitle_margin_x_text;
        [SubtitleSettingsState] get_subtitle_margin_y_text, set_subtitle_margin_y_text;
        [SubtitleSettingsState] get_open_subtitles_threshold_text, set_open_subtitles_threshold_text;
        [SubtitleSettingsState] get_subtitle_font_size_text, set_subtitle_font_size_text;
        [SubtitleSettingsState] get_subtitle_outline_size_text, set_subtitle_outline_size_text;
        [SubtitleSettingsState] get_subtitle_shadow_offset_text, set_subtitle_shadow_offset_text;
        [SubtitleSettingsState] get_subtitle_blur_text, set_subtitle_blur_text;
        [SubtitleSettingsState] get_subtitle_spacing_text, set_subtitle_spacing_text;
        [VideoSettingsState] get_video_threads_text, set_video_threads_text;
        [VideoSettingsState] get_tone_mapping_target_peak_text, set_tone_mapping_target_peak_text;
        [VideoSettingsState] get_tone_mapping_param_text, set_tone_mapping_param_text;
        [WindowSizingSettings] get_initial_window_size_value_text, set_initial_window_size_value_text;
        [WindowSizingSettings] get_initial_window_x_offset_text, set_initial_window_x_offset_text;
        [WindowSizingSettings] get_initial_window_y_offset_text, set_initial_window_y_offset_text;
    );
    assert!(refused.get() >= 20, "{} fields refuse text", refused.get());
}
