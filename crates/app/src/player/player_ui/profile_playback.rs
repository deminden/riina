//! Share live playback preferences among players using the same profile.
mod audio;
mod cache;
mod connection;
mod controls;

use super::{PlayerContext, volume_preference::VolumePreference};
use crate::{PlayerWindow, PreferencesWindow, key_binding_preferences, osc_preferences};
use riina_core::{
    Command, Playback, Preferences,
    audio_preferences::{Driver, LiveOption},
    key_bindings::Settings as KeyBindings,
    network_preferences::{LiveCache, LiveConnection},
    osc_preferences::{ControllerOptions, TimePrecision},
    subtitle_controls::{AutoLoadPreferences, BorderStyle},
    video_controls::HardwareDecoder,
};
use riina_ui::{PlaybackTimelineState, PlayerControlActions};
use slint::ComponentHandle;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    time::Duration,
};

#[derive(Default)]
pub(super) struct ProfilePlayback {
    players: RefCell<Vec<Weak<PlayerPreferences>>>,
    volumes: RefCell<BTreeMap<PathBuf, Weak<VolumePreference>>>,
    pub(super) form: crate::platform::preferences::ControllerOptionsForm,
}

struct PlayerPreferences {
    context: PlayerContext,
    form: RefCell<slint::Weak<PreferencesWindow>>,
    startup_audio_driver: Driver,
    pending_audio: RefCell<Vec<LiveOption>>,
    retry_audio: slint::Timer,
    pending_connection: RefCell<LiveConnection>,
    retry_connection: slint::Timer,
    pending_cache: Cell<LiveCache>,
    retry_cache: slint::Timer,
    retry_font: slint::Timer,
    retry_border_style: slint::Timer,
}

#[derive(Clone)]
enum SubtitleEdit {
    Font(String),
    BorderStyle(BorderStyle),
}

impl PlayerPreferences {
    fn apply_subtitle(self: &Rc<Self>, edit: SubtitleEdit) {
        let (timer, command) = match &edit {
            SubtitleEdit::Font(font) => (&self.retry_font, Command::SubtitleFont(font.clone())),
            SubtitleEdit::BorderStyle(style) => (
                &self.retry_border_style,
                Command::SubtitleBorderStyle(*style),
            ),
        };
        timer.stop();
        if self.context.app().is_none() {
            return;
        }
        match self.context.commands().send(command) {
            Ok(()) => {}
            Err(riina_mpv::EngineError::QueueFull) => {
                let player = Rc::downgrade(self);
                timer.start(
                    slint::TimerMode::SingleShot,
                    Duration::from_millis(50),
                    move || {
                        if let Some(player) = player.upgrade() {
                            player.apply_subtitle(edit.clone());
                        }
                    },
                );
            }
            Err(error) => self.context.report(error),
        }
    }
}

#[derive(Clone)]
pub(crate) struct ProfilePlaybackBinding {
    profile: Rc<ProfilePlayback>,
    player: Rc<PlayerPreferences>,
}

impl ProfilePlaybackBinding {
    pub(crate) fn attach(&self, form: &PreferencesWindow) {
        self.player.form.replace(form.as_weak());
        self.profile
            .connect_key_binding_files(self.player.context.preferences_path(), form);
    }

    pub(crate) fn publish_key_bindings(&self, settings: &KeyBindings) {
        self.profile
            .publish_key_bindings(self.player.context.preferences_path(), settings);
    }

    pub(crate) fn publish_always_float_on_top(&self, enabled: bool) {
        self.profile
            .publish_always_float_on_top(self.player.context.preferences_path(), enabled);
    }

    pub(crate) fn publish_subtitle_font(&self, font: &str) {
        self.player.retry_font.stop();
        self.profile.publish_subtitle_font(
            self.player.context.preferences_path(),
            Some(&self.player),
            font,
        );
    }

    pub(crate) fn publish_subtitle_border_style(&self, style: BorderStyle) {
        self.player.retry_border_style.stop();
        self.profile.publish_subtitle_border_style(
            self.player.context.preferences_path(),
            Some(&self.player),
            style,
        );
    }

    pub(crate) fn publish_subtitle_auto_load(&self, settings: &AutoLoadPreferences) {
        self.profile.publish_subtitle_auto_load(
            self.player.context.preferences_path(),
            Some(&self.player),
            settings,
        );
    }
}

impl ProfilePlayback {
    pub(super) fn publish_always_float_on_top(&self, path: &Path, enabled: bool) {
        self.for_each_player(path, |player, app| {
            player.context.preferences().adopt_committed(|saved| {
                saved.always_float_on_top = enabled;
            });
            crate::player::window_level::apply_preference(app, enabled);
            if let Some(form) = player.form.borrow().upgrade() {
                form.set_always_float_on_top(enabled);
            }
        });
    }

    pub(super) fn publish_hardware_decoder(
        &self,
        path: &Path,
        source: &PlayerWindow,
        mode: HardwareDecoder,
    ) {
        let index = crate::codec_preferences::index(mode);
        self.for_each_player(path, |player, app| {
            if !std::ptr::eq(app.window(), source.window()) {
                player.context.preferences().adopt_committed(|saved| {
                    saved.hardware_decoder = mode;
                });
                if let Err(error) = player
                    .context
                    .commands()
                    .send(Command::HardwareDecoding(mode))
                {
                    player.context.report(error);
                }
                app.global::<riina_ui::PlayerPreferences>()
                    .set_hardware_decoder_index(index);
            }
            if let Some(form) = player.form.borrow().upgrade() {
                form.set_hardware_decoder_index(index);
            }
        });
    }

    pub(super) fn connect_key_binding_files(
        self: &Rc<Self>,
        path: &Path,
        form: &PreferencesWindow,
    ) {
        let profile = Rc::downgrade(self);
        let path = path.to_owned();
        form.global::<riina_ui::KeyBindingSettingsState>()
            .on_profile_file_changed(move |name| {
                if let Some(profile) = profile.upgrade() {
                    profile.reload_key_bindings(&path, name.as_str());
                }
            });
    }

    pub(super) fn publish_key_bindings(&self, path: &Path, settings: &KeyBindings) {
        let bindings = key_binding_preferences::load_bindings(&settings.current_profile);
        self.for_each_player(path, |player, app| {
            player.context.preferences().adopt_committed(|saved| {
                saved.key_bindings.clone_from(settings);
            });
            match &bindings {
                Ok(bindings) => key_binding_preferences::install_bindings(
                    app,
                    settings,
                    bindings.clone(),
                    player.context.playback().clone(),
                ),
                Err(_) => key_binding_preferences::install_player(
                    app,
                    settings,
                    player.context.playback().clone(),
                ),
            }
            refresh_key_binding_form(player, settings);
        });
        crate::platform::browser_activation::refresh_idle_menu();
    }

    fn reload_key_bindings(&self, path: &Path, name: &str) {
        let Ok(bindings) = key_binding_preferences::load_bindings(name) else {
            return;
        };
        self.for_each_player(path, |player, app| {
            let settings = player.context.preferences().snapshot().key_bindings;
            if settings.current_profile == name {
                key_binding_preferences::install_bindings(
                    app,
                    &settings,
                    bindings.clone(),
                    player.context.playback().clone(),
                );
                refresh_key_binding_form(player, &settings);
            }
        });
        crate::platform::browser_activation::refresh_idle_menu();
    }

    pub(super) fn volume(&self, path: &Path, prefs: &Preferences) -> Rc<VolumePreference> {
        let mut volumes = self.volumes.borrow_mut();
        volumes.retain(|_, service| service.strong_count() > 0);
        if let Some(volume) = volumes.get(path).and_then(Weak::upgrade) {
            return volume;
        }
        let volume = Rc::new(VolumePreference::new(path, prefs));
        volumes.insert(path.to_owned(), Rc::downgrade(&volume));
        volume
    }

    pub(super) fn connect(
        self: &Rc<Self>,
        app: &PlayerWindow,
        context: &PlayerContext,
    ) -> ProfilePlaybackBinding {
        let player = Rc::new(PlayerPreferences {
            context: context.clone(),
            form: RefCell::default(),
            startup_audio_driver: context.preferences().snapshot().audio.driver,
            pending_audio: RefCell::default(),
            retry_audio: slint::Timer::default(),
            pending_connection: RefCell::default(),
            retry_connection: slint::Timer::default(),
            pending_cache: Cell::default(),
            retry_cache: slint::Timer::default(),
            retry_font: slint::Timer::default(),
            retry_border_style: slint::Timer::default(),
        });
        let mut players = self.players.borrow_mut();
        players.retain(|target| target.strong_count() > 0);
        players.push(Rc::downgrade(&player));
        drop(players);

        let actions = app.global::<PlayerControlActions>();
        crate::platform::bind_controller_alignment_feedback(app);
        let clocks = Rc::clone(self);
        let binding = ProfilePlaybackBinding {
            profile: self.clone(),
            player: player.clone(),
        };
        actions.on_publish_controller_options(move || {
            if let Some(app) = player.context.app() {
                clocks.publish(
                    player.context.preferences_path(),
                    osc_preferences::player_controller_options(&app),
                );
            }
        });
        let toggle = context.clone();
        actions.on_toggle_time_display(move || {
            save(&toggle, |options| {
                options.show_remaining_time = !options.show_remaining_time;
            });
        });
        let select = context.clone();
        actions.on_select_time_precision(move |index| {
            if let Some(precision) = TimePrecision::from_index(index) {
                save(&select, |options| options.time_precision = precision);
            }
        });
        binding
    }

    #[cfg(target_os = "macos")]
    pub(super) fn adopt_application_font(&self, path: &Path, font: &str) {
        self.publish_subtitle_font(path, None, font);
    }

    fn publish_subtitle_font(
        &self,
        path: &Path,
        source: Option<&Rc<PlayerPreferences>>,
        font: &str,
    ) {
        self.for_each_player(path, |player, _| {
            if source.is_some_and(|source| Rc::ptr_eq(source, player)) {
                return;
            }
            player.context.preferences().adopt_committed(|saved| {
                saved.subtitle_font = font.to_owned();
            });
            if let Some(form) = player.form.borrow().upgrade() {
                form.global::<crate::SubtitleSettingsState>()
                    .set_subtitle_font(font.into());
            }
            player.apply_subtitle(SubtitleEdit::Font(font.to_owned()));
        });
    }

    #[cfg(target_os = "macos")]
    pub(super) fn adopt_application_subtitle_border_style(&self, path: &Path, style: BorderStyle) {
        self.publish_subtitle_border_style(path, None, style);
    }

    fn publish_subtitle_border_style(
        &self,
        path: &Path,
        source: Option<&Rc<PlayerPreferences>>,
        style: BorderStyle,
    ) {
        self.for_each_player(path, |player, app| {
            if source.is_some_and(|source| Rc::ptr_eq(source, player)) {
                return;
            }
            player.context.preferences().adopt_committed(|saved| {
                saved.subtitle_text_style.border_style = style;
            });
            app.global::<riina_ui::PlayerPreferences>()
                .set_subtitle_border_style_index(style.index());
            if let Some(form) = player.form.borrow().upgrade() {
                form.global::<crate::SubtitleSettingsState>()
                    .set_subtitle_border_style_index(style.index());
            }
            player.apply_subtitle(SubtitleEdit::BorderStyle(style));
        });
    }

    #[cfg(target_os = "macos")]
    pub(super) fn adopt_application_subtitle_auto_load(
        &self,
        path: &Path,
        settings: &AutoLoadPreferences,
    ) {
        self.publish_subtitle_auto_load(path, None, settings);
    }

    fn publish_subtitle_auto_load(
        &self,
        path: &Path,
        source: Option<&Rc<PlayerPreferences>>,
        settings: &AutoLoadPreferences,
    ) {
        self.for_each_player(path, |player, app| {
            if source.is_some_and(|source| Rc::ptr_eq(source, player)) {
                return;
            }
            player.context.preferences().adopt_committed(|saved| {
                saved.subtitle_auto_load.clone_from(settings);
            });
            crate::subtitle_auto_load_preferences::install_player(app, settings);
            if let Some(form) = player.form.borrow().upgrade() {
                crate::subtitle_auto_load_preferences::install_window(&form, settings);
            }
        });
    }

    pub(super) fn publish(&self, path: &Path, options: ControllerOptions) {
        self.publish_players(path, options);
        self.form.publish(path, options);
    }

    pub(super) fn publish_players(&self, path: &Path, options: ControllerOptions) {
        self.for_each_player(path, |player, app| {
            let target = &player.context;
            target
                .preferences()
                .adopt_committed(|saved| saved.control_bar.controller = options);
            osc_preferences::install_player_controller_options(app, options);
            let state = riina_core::sync::lock(target.playback()).clone();
            update_labels(app, &state);
            app.global::<PlayerControlActions>()
                .invoke_refresh_controller_options();
        });
    }

    fn for_each_player(
        &self,
        path: &Path,
        mut update: impl FnMut(&Rc<PlayerPreferences>, &PlayerWindow),
    ) {
        let players = self.players.borrow().clone();
        for player in players.into_iter().filter_map(|target| target.upgrade()) {
            if player.context.preferences_path() == path
                && let Some(app) = player.context.app()
            {
                update(&player, &app);
            }
        }
    }
}

fn refresh_key_binding_form(player: &PlayerPreferences, settings: &KeyBindings) {
    if let Some(form) = player.form.borrow().upgrade()
        && let Err(error) = key_binding_preferences::refresh(&form, settings)
    {
        player.context.report(error);
    }
}

pub(super) fn update_labels(app: &PlayerWindow, state: &Playback) {
    let options = osc_preferences::player_controller_options(app);
    let timeline = app.global::<PlaybackTimelineState>();
    timeline.set_position_label(options.elapsed_label(state.timeline_position()).into());
    timeline.set_duration_label(options.end_label(state).into());
}

fn save(context: &PlayerContext, edit: impl FnOnce(&mut ControllerOptions)) {
    let Some(app) = context.app() else {
        return;
    };
    let model = context.preferences();
    let mut candidate = model.snapshot();
    edit(&mut candidate.control_bar.controller);
    let options = candidate.control_bar.controller;
    if let Err(error) = model.save(candidate) {
        context.report(error);
        return;
    }
    osc_preferences::install_player_controller_options(&app, options);
    app.global::<PlayerControlActions>()
        .invoke_publish_controller_options();
    context.activity();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::model::PreferenceModel;
    use std::sync::{Arc, Mutex};

    pub(super) type TestPlayer = (
        PlayerWindow,
        riina_mpv::RecordingEngine,
        PreferenceModel,
        ProfilePlaybackBinding,
        PreferencesWindow,
    );

    pub(super) fn attach(
        profiles: &Rc<ProfilePlayback>,
        path: &Path,
    ) -> Result<TestPlayer, slint::PlatformError> {
        attach_with_profile(profiles, path, Preferences::default())
    }

    fn attach_with_profile(
        profiles: &Rc<ProfilePlayback>,
        path: &Path,
        preferences: Preferences,
    ) -> Result<TestPlayer, slint::PlatformError> {
        let app = PlayerWindow::new()?;
        let (commands, engine) = riina_mpv::CommandSender::recording(8);
        let model = PreferenceModel::new(path.to_owned(), preferences);
        let context = PlayerContext::new(
            &app,
            commands,
            Default::default(),
            model.clone(),
            None,
            path.to_owned(),
        );
        let binding = profiles.connect(&app, &context);
        let form = PreferencesWindow::new()?;
        binding.attach(&form);
        Ok((app, engine, model, binding, form))
    }

    fn assert_subtitle_border_style(
        model: &PreferenceModel,
        form: &PreferencesWindow,
        style: BorderStyle,
    ) {
        assert_eq!(model.snapshot().subtitle_text_style.border_style, style);
        let subtitles = form.global::<crate::SubtitleSettingsState>();
        assert_eq!(subtitles.get_subtitle_border_style_index(), style.index());
    }

    #[test]
    fn float_on_top_reaches_players_and_forms_using_the_same_profile()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let directory = riina_test_support::TempDir::new("profile-float-on-top")?;
        let shared = directory.path().join("shared.json");
        let other = directory.path().join("other.json");
        let profiles = Rc::new(ProfilePlayback::default());
        let (source_app, _, source_model, source, source_form) = attach(&profiles, &shared)?;
        let (peer, _, peer_model, _peer_binding, peer_form) = attach(&profiles, &shared)?;
        let (other_app, _, other_model, _other_binding, other_form) = attach(&profiles, &other)?;
        for app in [&source_app, &peer, &other_app] {
            app.set_loaded(true);
            app.set_paused(false);
        }
        for enabled in [true, false] {
            let mut selected = source_model.snapshot();
            selected.always_float_on_top = enabled;
            source_model.save(selected)?;
            source.publish_always_float_on_top(enabled);
            assert_eq!(source_app.get_native_window_on_top(), enabled);
            assert_eq!(peer.get_native_window_on_top(), enabled);
            assert_eq!(source_form.get_always_float_on_top(), enabled);
            assert_eq!(peer_form.get_always_float_on_top(), enabled);
            assert_eq!(peer_model.snapshot().always_float_on_top, enabled);
            assert!(!other_app.get_native_window_on_top());
            assert!(!other_model.snapshot().always_float_on_top);
            assert!(!other_form.get_always_float_on_top());
        }
        Ok(())
    }

    #[test]
    fn preferred_device_reaches_the_source_and_peer_engines_and_survives_absence()
    -> Result<(), Box<dyn std::error::Error>> {
        use riina_core::audio_preferences::OutputDevice;

        i_slint_backend_testing::init_no_event_loop();
        let directory = riina_test_support::TempDir::new("profile-device")?;
        let shared = directory.path().join("shared.json");
        let other = directory.path().join("other.json");
        let profiles = Rc::new(ProfilePlayback::default());
        let (_source, source_engine, _source_model, source, _source_form) =
            attach(&profiles, &shared)?;
        let (_peer, peer_engine, peer_model, peer, peer_form) = attach(&profiles, &shared)?;
        let mut outdated = Preferences::default();
        outdated.audio.driver = Driver::Wasapi;
        let (_outdated, outdated_engine, outdated_model, _outdated_binding, _outdated_form) =
            attach_with_profile(&profiles, &shared, outdated)?;
        let (_other, other_engine, other_model, _other_binding, _other_form) =
            attach(&profiles, &other)?;
        let device = OutputDevice {
            name: format!("{}/speakers", Driver::platform_default().native_value()),
            description: "Fixture speakers".into(),
        };
        let peer_default = peer_model.snapshot().audio.preferred_device();
        let context = &peer.player.context;
        Arc::make_mut(&mut context.playback().lock().unwrap()).audio_devices =
            Arc::new(vec![device.clone()]);

        source.publish_audio_output(LiveOption::PreferredDevice(device.clone()));
        let expected = Command::SetAudioOptions(vec![LiveOption::PreferredDevice(device.clone())]);
        assert_eq!(source_engine.commands.try_recv(), Ok(expected.clone()));
        assert_eq!(peer_engine.commands.try_recv(), Ok(expected));
        assert_eq!(peer_model.snapshot().audio.preferred_device(), device);
        let devices = peer_form.global::<riina_ui::AudioSettingsState>();
        assert_eq!(devices.get_audio_device_index(), 1);
        let caption = || {
            use slint::Model;
            devices.get_audio_device_options().row_data(1).unwrap()
        };
        assert!(!caption().contains("missing"));
        crate::audio_preferences::refresh_devices(&peer_form, &[]);
        assert_eq!(devices.get_audio_device_index(), 1);
        assert!(caption().contains("missing"));
        assert_eq!(peer_model.snapshot().audio.preferred_device(), device);
        assert!(peer_engine.commands.try_recv().is_err());
        assert!(outdated_engine.commands.try_recv().is_err());
        assert_eq!(outdated_model.snapshot().audio.preferred_device(), device);
        assert!(other_engine.commands.try_recv().is_err());
        assert_eq!(
            other_model.snapshot().audio.preferred_device(),
            peer_default
        );
        Ok(())
    }

    #[test]
    fn a_new_audio_driver_supersedes_unsent_choices_for_the_interim_driver()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let directory = riina_test_support::TempDir::new("profile-output-switch")?;
        let path = directory.path().join("shared.json");
        let profiles = Rc::new(ProfilePlayback::default());
        let (_source, _, _, source, _source_form) = attach(&profiles, &path)?;
        let (_peer, peer_engine, peer_model, peer, _peer_form) = attach(&profiles, &path)?;
        let commands = peer.player.context.commands();
        for _ in 0..8 {
            commands.send(Command::ToggleMute)?;
        }
        let preferred = |driver| riina_core::audio_preferences::OutputDevice {
            name: format!("{driver}/speaker"),
            description: "Fixture speakers".into(),
        };
        source.publish_audio_output(LiveOption::OutputDriver {
            driver: Driver::AvFoundation,
            preferred_device: preferred("avfoundation"),
        });
        source.publish_audio_output(LiveOption::PreferredDevice(preferred("avfoundation")));
        let final_output = LiveOption::OutputDriver {
            driver: Driver::CoreAudio,
            preferred_device: preferred("coreaudio"),
        };
        source.publish_audio_output(final_output.clone());
        assert_eq!(peer_engine.commands.try_iter().count(), 8);

        peer.player.apply_pending_audio();
        assert_eq!(
            peer_engine.commands.try_iter().collect::<Vec<_>>(),
            [Command::SetAudioOptions(vec![final_output])]
        );
        assert_eq!(peer_model.snapshot().audio.driver, Driver::CoreAudio);
        assert_eq!(
            peer_model.snapshot().audio.preferred_device(),
            preferred("coreaudio")
        );
        Ok(())
    }

    #[test]
    fn queued_audio_updates_keep_unrelated_values_and_replace_older_edits()
    -> Result<(), Box<dyn std::error::Error>> {
        use riina_core::audio_preferences::Gapless;

        i_slint_backend_testing::init_no_event_loop();
        let directory = riina_test_support::TempDir::new("profile-audio-retry")?;
        let path = directory.path().join("shared.json");
        let profiles = Rc::new(ProfilePlayback::default());
        let (_source, _source_engine, _source_model, source, _source_form) =
            attach(&profiles, &path)?;
        let (_peer, peer_engine, peer_model, peer, _peer_form) = attach(&profiles, &path)?;
        let commands = peer.player.context.commands();
        for _ in 0..8 {
            commands.send(Command::ToggleMute)?;
        }
        source.publish_audio(&[
            LiveOption::DecoderThreads(4),
            LiveOption::Gapless(Gapless::Strong),
        ]);
        source.publish_audio(&[LiveOption::Gapless(Gapless::Disabled)]);
        assert_eq!(peer_engine.commands.try_iter().count(), 8);

        // A successful local edit must supersede its unsent peer value.
        commands.send(Command::SetAudioOptions(vec![LiveOption::DecoderThreads(
            8,
        )]))?;
        peer.publish_audio(&[LiveOption::DecoderThreads(8)]);
        peer.player.apply_pending_audio();
        assert_eq!(
            peer_engine.commands.try_iter().collect::<Vec<_>>(),
            [
                Command::SetAudioOptions(vec![LiveOption::DecoderThreads(8)]),
                Command::SetAudioOptions(vec![LiveOption::Gapless(Gapless::Disabled)]),
            ]
        );
        assert_eq!(peer_model.snapshot().audio.gapless, Gapless::Disabled);
        Ok(())
    }

    #[test]
    fn audio_and_subtitle_defaults_reach_peer_players_and_forms_on_the_same_profile()
    -> Result<(), Box<dyn std::error::Error>> {
        use riina_core::{
            audio_preferences::{Gapless, ReplayGain, ReplayGainOptions},
            subtitle_controls::AutoLoadMode,
        };
        use std::sync::mpsc::TryRecvError;

        i_slint_backend_testing::init_no_event_loop();
        let directory = riina_test_support::TempDir::new("profile-replay-gain")?;
        let shared = directory.path().join("shared.json");
        let other = directory.path().join("other.json");
        let profiles = Rc::new(ProfilePlayback::default());
        let (source_app, source_engine, source_model, source, _source_form) =
            attach(&profiles, &shared)?;
        let (peer, peer_engine, peer_model, _peer_binding, peer_form) = attach(&profiles, &shared)?;
        let (other_app, other_engine, other_model, _other_binding, _other_form) =
            attach(&profiles, &other)?;
        let mut selected = source_model.snapshot();
        let previous = selected.audio.replay_gain_options();
        let options = ReplayGainOptions {
            mode: ReplayGain::Album,
            preamp: -2.5,
            ..previous
        };
        let edits = [
            LiveOption::PreferredLanguages("ja,eng".into()),
            LiveOption::ReplayGain(options),
            LiveOption::Gapless(Gapless::Strong),
        ];
        for edit in &edits {
            edit.apply_to(&mut selected.audio);
        }
        source_model.save(selected)?;
        source.publish_audio(&edits);

        assert_eq!(source_engine.commands.try_recv(), Err(TryRecvError::Empty));
        assert_eq!(
            peer_engine.commands.try_recv(),
            Ok(Command::SetAudioOptions(edits.to_vec()))
        );
        assert_eq!(peer_model.snapshot().audio.replay_gain_options(), options);
        assert_eq!(peer_model.snapshot().audio.gapless, Gapless::Strong);
        let audio = peer_form.global::<riina_ui::AudioSettingsState>();
        assert_eq!(audio.get_audio_replay_gain_index(), 2);
        assert_eq!(audio.get_audio_replay_gain_preamp_text(), "-2.5");
        assert_eq!(audio.get_audio_preferred_languages(), "ja,eng");
        assert_eq!(audio.get_audio_gapless_index(), 2);
        assert_eq!(other_engine.commands.try_recv(), Err(TryRecvError::Empty));
        assert_eq!(other_model.snapshot().audio.replay_gain_options(), previous);

        let mut selected = source_model.snapshot();
        selected.subtitle_font = "Test family".into();
        source_model.save(selected)?;
        source.publish_subtitle_font("Test family");
        assert_eq!(source_engine.commands.try_recv(), Err(TryRecvError::Empty));
        assert_eq!(
            peer_engine.commands.try_recv(),
            Ok(Command::SubtitleFont("Test family".into()))
        );
        assert_eq!(peer_model.snapshot().subtitle_font, "Test family");
        assert_eq!(
            peer_form
                .global::<crate::SubtitleSettingsState>()
                .get_subtitle_font(),
            "Test family"
        );
        assert_eq!(other_engine.commands.try_recv(), Err(TryRecvError::Empty));

        let style = BorderStyle::BackgroundBox;
        let mut selected = source_model.snapshot();
        selected.subtitle_text_style.border_style = style;
        source_model.save(selected)?;
        source.publish_subtitle_border_style(style);
        assert_eq!(
            peer_engine.commands.try_recv(),
            Ok(Command::SubtitleBorderStyle(style))
        );
        assert_subtitle_border_style(&peer_model, &peer_form, style);

        let discovery = AutoLoadPreferences {
            mode: AutoLoadMode::Filename,
            priority_keywords: "forced".into(),
            search_paths: "./captions".into(),
        };
        let mut selected = source_model.snapshot();
        selected.subtitle_auto_load = discovery.clone();
        source_model.save(selected)?;
        source.publish_subtitle_auto_load(&discovery);
        assert_eq!(peer_model.snapshot().subtitle_auto_load, discovery);
        assert_eq!(
            crate::subtitle_auto_load_preferences::current_player(&peer)?,
            discovery
        );
        assert_eq!(
            crate::subtitle_auto_load_preferences::current_window(&peer_form)?,
            discovery
        );
        assert_eq!(
            other_model.snapshot().subtitle_auto_load,
            AutoLoadPreferences::default()
        );
        assert_eq!(source_engine.commands.try_recv(), Err(TryRecvError::Empty));
        assert_eq!(peer_engine.commands.try_recv(), Err(TryRecvError::Empty));

        let settings = KeyBindings {
            current_profile: "Movist Default".into(),
            use_system_media_controls: false,
            ..KeyBindings::default()
        };
        let mut selected = source_model.snapshot();
        selected.key_bindings = settings.clone();
        source_model.save(selected)?;
        source.publish_key_bindings(&settings);
        assert_eq!(peer_model.snapshot().key_bindings, settings);
        assert_eq!(other_model.snapshot().key_bindings, KeyBindings::default());
        assert_eq!(
            peer_form
                .global::<riina_ui::KeyBindingSettingsState>()
                .get_key_binding_current_profile(),
            "Movist Default"
        );
        for player in [&source_app, &peer] {
            let seek = Rc::new(std::cell::Cell::new(0.0));
            let captured = seek.clone();
            player
                .global::<riina_ui::PlayerMenuActions>()
                .on_seek_relative(move |seconds| captured.set(seconds));
            let controls = player.global::<PlayerControlActions>();
            assert!(controls.invoke_dispatch_key_binding(
                slint::platform::Key::LeftArrow.into(),
                false,
                false,
                false,
                false,
                false,
            ));
            assert_eq!(seek.get(), -10.0);
            assert!(!controls.invoke_dispatch_key_binding(
                "PLAY".into(),
                false,
                false,
                false,
                false,
                false
            ));
        }
        assert_ne!(
            other_app
                .global::<riina_ui::PlayerPreferences>()
                .get_key_binding_current_profile(),
            "Movist Default"
        );
        Ok(())
    }

    #[test]
    fn controller_gestures_update_paused_players_and_merge_with_other_edits()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let directory = riina_test_support::TempDir::new("controller-clock")?;
        let path = directory.path().join("preferences.json");
        let clocks = Rc::new(ProfilePlayback::default());
        let first = PlayerWindow::new()?;
        let second = PlayerWindow::new()?;
        let (commands, _engine) = riina_mpv::CommandSender::recording(8);
        let playback = Arc::new(Mutex::new(Arc::new(Playback {
            duration: Some(60.0),
            position: Some(30.0),
            remaining_time: Some(30.0),
            scaled_remaining_time: Some(15.0),
            paused: true,
            ..Default::default()
        })));
        let attach = |app| {
            let model = PreferenceModel::new(path.clone(), Preferences::default());
            let context = PlayerContext::new(
                app,
                commands.clone(),
                playback.clone(),
                model.clone(),
                None,
                path.clone(),
            );
            clocks.connect(app, &context);
            model
        };
        let first_model = attach(&first);
        let second_model = attach(&second);
        first
            .global::<PlayerControlActions>()
            .invoke_toggle_time_display();
        second
            .global::<PlayerControlActions>()
            .invoke_select_time_precision(3);
        for app in [&first, &second] {
            let timeline = app.global::<PlaybackTimelineState>();
            assert_eq!(timeline.get_position_label(), "00:30.000");
            assert_eq!(timeline.get_duration_label(), "-00:30.000");
        }

        let mut edited = first_model.snapshot();
        edited.volume = 37.0;
        first_model.save(edited)?;
        let saved = Preferences::parse(&std::fs::read_to_string(&path)?)?;
        assert_eq!(
            saved.control_bar.controller,
            second_model.snapshot().control_bar.controller
        );
        assert!(saved.control_bar.controller.show_remaining_time);
        assert_eq!(
            saved.control_bar.controller.time_precision,
            TimePrecision::Milliseconds
        );
        assert!((saved.volume - 37.0).abs() < f64::EPSILON);
        Ok(())
    }
}
