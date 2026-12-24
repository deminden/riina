//! Characterise the real player callbacks without opening a native window or libmpv.

mod input_bindings;
mod lifecycle;
mod playlist;
mod recent_documents;
mod timeline_ranges;
mod timer_leaks;
mod transport;

use super::{
    ApplicationServices, EngineStart, InitialMedia, PlayerWindow, SessionResource, SessionStartup,
    UiSession, WelcomeWindow, configure_with_engine,
};
pub(super) use lifecycle::DropProbe;
use riina_core::{Command, Playback};
use riina_mpv::{CommandSender, RecordingEngine, StartupOptions};
use riina_test_support::{TempDir, run_isolated_test};
use std::{cell::RefCell, io, path::PathBuf, rc::Rc, sync::mpsc::TryRecvError, time::Duration};

pub(crate) struct Harness {
    pub(crate) app: PlayerWindow,
    pub(crate) session: UiSession,
    pub(crate) engine: Rc<RecordingEngine>,
    pub(crate) sender: CommandSender,
    startup_options: Rc<RefCell<StartupOptions>>,
    startup_commands: Vec<Command>,
}

impl Harness {
    pub(crate) fn start(
        path: PathBuf,
        capture_before_navigation: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::start_with_media(path, capture_before_navigation, InitialMedia::default())
    }

    fn start_with_media(
        path: PathBuf,
        capture_before_navigation: bool,
        media: InitialMedia,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::start_in_application(
            path,
            capture_before_navigation,
            media,
            ApplicationServices::default(),
            None,
        )
    }

    fn start_in_application(
        path: PathBuf,
        capture_before_navigation: bool,
        media: InitialMedia,
        application: ApplicationServices,
        welcome: Option<&WelcomeWindow>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let loaded = crate::preference_load::load(&path)?;
        let app = PlayerWindow::new()?;
        app.set_native_video(capture_before_navigation);
        let (commands, engine) = CommandSender::recording(64);
        let engine = Rc::new(engine);
        let startup_options = Rc::new(RefCell::new(StartupOptions::default()));
        let session = configure_with_engine(
            &app,
            None,
            media,
            welcome,
            loaded,
            SessionStartup {
                media_geometry: Default::default(),
                application,
                engine: EngineStart::Recording {
                    engine: engine.clone(),
                    commands: commands.clone(),
                    profile: path,
                    capture_before_navigation,
                    startup_options: startup_options.clone(),
                },
            },
        )?;
        // These tests exercise subsequent application intents independently of startup.
        let startup_commands: Vec<_> = engine.commands.try_iter().collect();
        assert!(!startup_commands.is_empty());
        Ok(Self {
            app,
            session,
            engine,
            sender: commands,
            startup_options,
            startup_commands,
        })
    }

    #[track_caller]
    pub(in crate::player) fn expect(&self, command: Command) {
        assert_eq!(self.engine.commands.try_recv(), Ok(command));
        self.expect_idle();
    }

    #[track_caller]
    fn expect_idle(&self) {
        assert_eq!(self.engine.commands.try_recv(), Err(TryRecvError::Empty));
    }

    pub(in crate::player) fn publish(
        &self,
        state: Playback,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.engine.publish(state);
        drain_observations()
    }
}

// The observer posts to Slint's event queue. Drain it without advancing
// clocks, opening a native surface, or sleeping.
fn drain_observations() -> Result<(), Box<dyn std::error::Error>> {
    slint::invoke_from_event_loop(|| {
        let _ = slint::quit_event_loop();
    })?;
    slint::run_event_loop_until_quit()?;
    Ok(())
}

#[test]
fn player_callbacks_and_playback_projection_work_headlessly() -> io::Result<()> {
    // Slint registers a process-wide proxy for a backend with an event loop.
    // Keep it out of the process running the other widget and app tests.
    let profile = TempDir::new("player-glue")?;
    run_isolated_test(
        module_path!(),
        "player_glue_worker",
        Duration::from_secs(15),
        |command| {
            command
                .arg("--ignored")
                .env("RIINA_TEST_GLUE_PROFILE", profile.path());
        },
    )
}

#[test]
#[ignore = "Uses Slint's process-wide event loop in an isolated test process"]
fn player_glue_worker() -> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_integration_test_with_mock_time();
    #[cfg(target_os = "windows")]
    crate::platform::exercise_playlist_drop_callbacks()?;
    let profile = PathBuf::from(
        std::env::var_os("RIINA_TEST_GLUE_PROFILE").ok_or("Expected an isolated test profile")?,
    );
    lifecycle::exercise_startup(&profile)?;
    input_bindings::exercise_script_key_ownership(&profile)?;
    lifecycle::exercise_teardown(&profile)?;
    lifecycle::exercise_idle_managed_player(&profile)?;
    recent_documents::exercise_shared_recents(&profile)?;
    recent_documents::exercise_recent_folder(&profile)?;
    lifecycle::exercise_shared_volume(&profile)?;
    let harness = Harness::start(profile.join("shared/preferences.json"), false)?;
    transport::exercise_transport_and_tracks(&harness);
    transport::exercise_transport_settings(&harness);
    transport::exercise_dialogs_and_relative_controls(&harness);
    transport::exercise_observation_and_volume(&harness)?;
    timeline_ranges::exercise_chapter_metadata_and_hover(&harness)?;
    transport::exercise_controller_arrows(&harness);
    timeline_ranges::exercise_timeline_generation(&profile)?;
    timeline_ranges::exercise_live_timeline(&profile)?;
    playlist::exercise_playlist_feedback(&profile)?;
    super::super::playlist_edits::tests::exercise_playlist_edit_order(&profile)?;
    super::super::playlist_edits::tests::exercise_scoped_playlist_edits(&profile)?;
    playlist::exercise_playlist_footer_menus(&profile)?;
    playlist::exercise_playlist_footer_selection(&profile)?;
    drop(harness);
    timer_leaks::exercise_timer_leaks(&profile)?;
    crate::auxiliary_windows::exercise_release(drain_observations)?;

    super::super::playlist_edits::tests::exercise_playlist_navigation_capture(&profile)
}
