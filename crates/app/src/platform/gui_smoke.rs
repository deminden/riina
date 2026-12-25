//! Opt-in start-up smoke driver used only by the extracted-package release
//! checks. The protocol (environment contract, stages, JSON report) is shared;
//! a per-OS [`Probe`] answers what only the operating system can.
use crate::PlayerWindow;
use crate::platform::PlatformError;
use crate::repeating_timer::RepeatingTimer;
use slint::ComponentHandle;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const SERVICE: &str = "package smoke";
/// Longest wait for state that follows playback or input after a short delay.
/// Native menus are refreshed at once when opened, but the smoke reads them
/// unopened. The controller can hide again while a slow machine catches up.
const SETTLE_LIMIT: Duration = Duration::from_secs(5);

pub(super) fn failed(cause: impl std::fmt::Display) -> PlatformError {
    PlatformError::failed(SERVICE, cause)
}

/// What only the operating system can answer during the smoke run.
pub(crate) trait Probe: 'static {
    /// Native surfaces whose bounds and identity must survive a volume change
    /// and each fullscreen round trip.
    type Surfaces: PartialEq;

    /// False once the native owner has closed; the run then stops ticking.
    fn is_live(&self) -> bool;
    fn surfaces(&self, app: &PlayerWindow) -> Result<Self::Surfaces, PlatformError>;
    /// Check the surfaces captured while fullscreen.
    fn check_fullscreen(&self, surfaces: &Self::Surfaces) -> Result<(), PlatformError>;
    /// Check the native menus once media is playing.
    fn check_playing_menus(&self) -> Result<(), PlatformError>;
    fn set_owner_minimized(&self, minimized: bool);
    fn owner_minimized(&self) -> bool;
}

type Surfaces<P> = <P as Probe>::Surfaces;

pub(crate) struct SmokeRun {
    _timer: RepeatingTimer,
}

#[derive(Clone, Copy)]
enum Stage {
    WaitForMedia,
    WaitForVolume,
    EnterFullscreen,
    WaitForFullscreen,
    RevealController,
    WaitForController,
    WaitForWindowed,
    DispatchProfileReturn,
    WaitForProfileFullscreen,
    WaitForProfileWindowed,
    WaitForMinimize,
    WaitForRestore,
}

struct Runner<P: Probe> {
    probe: P,
    stage: Stage,
    started: Instant,
    next: Instant,
    initial: Option<Surfaces<P>>,
    settle_due: Option<Instant>,
    volume: f32,
    position: f32,
    progressed: bool,
    checks: Vec<&'static str>,
    expect_recovery: bool,
}

impl<P: Probe> Runner<P> {
    fn new(probe: P) -> Self {
        let started = Instant::now();
        Self {
            probe,
            stage: Stage::WaitForMedia,
            started,
            next: started + Duration::from_secs(2),
            initial: None,
            settle_due: None,
            volume: 0.0,
            position: 0.0,
            progressed: false,
            checks: Vec::new(),
            expect_recovery: std::env::var_os("RIINA_GUI_SMOKE_EXPECT_RECOVERY").is_some(),
        }
    }

    fn tick(&mut self, app: &PlayerWindow) -> Result<bool, PlatformError> {
        let controls = app.controls_state();
        let actions = app.control_actions();
        if self.started.elapsed() > Duration::from_secs(40) {
            return Err(failed(format_args!(
                "GUI smoke timed out at stage {}: {}",
                self.stage as u8,
                app.get_status()
            )));
        }
        self.progressed |= !matches!(self.stage, Stage::WaitForMedia)
            && (app.timeline_state().get_position() - self.position).abs() > 0.1;
        let next = match self.stage {
            Stage::WaitForMedia => return self.initial_playback(app),
            Stage::WaitForVolume => {
                if (app.playback_audio().get_volume() - (self.volume - 5.0).max(0.0)).abs() > 0.1 {
                    return Ok(false);
                }
                if self.initial.as_ref() != Some(&self.probe.surfaces(app)?) {
                    return Err(failed(
                        "Volume update changed client bounds or menu identity",
                    ));
                }
                app.menu_actions().invoke_adjust_volume(5.0);
                self.checks.push("volume_preserves_surfaces");
                Stage::EnterFullscreen
            }
            Stage::EnterFullscreen => {
                actions.invoke_double_click_action(
                    riina_core::control_preferences::MouseAction::Fullscreen.index(),
                );
                Stage::WaitForFullscreen
            }
            Stage::WaitForFullscreen => {
                if !app.get_fullscreen() {
                    return Ok(false);
                }
                let snapshot = self.probe.surfaces(app)?;
                self.probe.check_fullscreen(&snapshot)?;
                controls.set_controls_visible(false);
                self.checks.push("double_click_fullscreen");
                Stage::RevealController
            }
            Stage::RevealController => {
                controls.set_controls_visible(true);
                actions.invoke_activity();
                app.window().request_redraw();
                crate::diagnostics::warn!("riina-gui-smoke: fullscreen controller revealed");
                Stage::WaitForController
            }
            Stage::WaitForController => {
                if !controls.get_controls_visible() || !controls.get_controls_rendered() {
                    self.stage = Stage::RevealController;
                    return self.keep_waiting(failed("Controller did not reveal"));
                }
                self.settle_due = None;
                self.probe.surfaces(app)?;
                self.checks.push("controller_reveal_keeps_native_surface");
                app.menu_actions().invoke_toggle_fullscreen();
                Stage::WaitForWindowed
            }
            Stage::WaitForWindowed => {
                if app.get_fullscreen() {
                    return Ok(false);
                }
                if self.initial.as_ref() != Some(&self.probe.surfaces(app)?) {
                    return Err(failed("Fullscreen exit did not restore bounds/menu"));
                }
                if !self.progressed {
                    return Err(failed("Playback stopped progressing during GUI smoke"));
                }
                check_preferences()?;
                self.checks.push("fullscreen_exit_and_playback_progress");
                Stage::DispatchProfileReturn
            }
            Stage::DispatchProfileReturn => {
                if !dispatch_key(app, slint::platform::Key::Return) {
                    return Err(failed("Encoded Return did not dispatch the active profile"));
                }
                Stage::WaitForProfileFullscreen
            }
            Stage::WaitForProfileFullscreen => {
                if !app.get_fullscreen() {
                    return Ok(false);
                }
                self.checks
                    .push("encoded_return_dispatches_profile_fullscreen");
                if !dispatch_key(app, slint::platform::Key::Escape) {
                    return Err(failed("Encoded Escape did not dispatch the active profile"));
                }
                Stage::WaitForProfileWindowed
            }
            Stage::WaitForProfileWindowed => {
                if app.get_fullscreen() {
                    return Ok(false);
                }
                if self.initial.as_ref() != Some(&self.probe.surfaces(app)?) {
                    return Err(failed("Profile fullscreen exit did not restore surfaces"));
                }
                self.checks
                    .push("encoded_escape_dispatches_profile_fullscreen_exit");
                app.player_preferences().set_pause_when_minimized(true);
                self.probe.set_owner_minimized(true);
                Stage::WaitForMinimize
            }
            Stage::WaitForMinimize => {
                if !self.probe.owner_minimized() || !app.get_paused() {
                    return Ok(false);
                }
                self.checks.push("minimize_pauses_native_owner");
                self.probe.set_owner_minimized(false);
                Stage::WaitForRestore
            }
            Stage::WaitForRestore => {
                if self.probe.owner_minimized() || app.get_paused() {
                    return Ok(false);
                }
                self.probe.surfaces(app)?;
                self.checks.push("restore_resumes_automatic_pause");
                return Ok(true);
            }
        };
        self.wait_for(next);
        Ok(false)
    }

    fn initial_playback(&mut self, app: &PlayerWindow) -> Result<bool, PlatformError> {
        if !app.get_loaded() || app.get_paused() || app.timeline_state().get_position() <= 0.1 {
            return Ok(false);
        }
        if self.expect_recovery {
            if !app.window().is_visible() {
                return Ok(false);
            }
            if app.get_startup_status().is_empty() {
                return Err(failed(
                    "The settings recovery notice was unavailable during playback",
                ));
            }
            self.checks.push("recovery_notice_during_playback");
            return Ok(true);
        }
        if let Err(error) = self.probe.check_playing_menus() {
            return self.keep_waiting(error);
        }
        self.settle_due = None;
        self.initial = Some(self.probe.surfaces(app)?);
        self.volume = app.playback_audio().get_volume();
        self.position = app.timeline_state().get_position();
        let path = crate::platform::preferences_path().map_err(failed)?;
        crate::preference_store::update(&path, &riina_core::Preferences::default(), |prefs| {
            prefs.video_threads = 7;
            prefs.load_icc_profile = false;
            prefs.audio.audio_threads = 3;
            prefs.network.user_agent = "Riina GUI smoke".into();
            prefs.hdr_tone_mapping.algorithm = riina_core::hdr_preferences::Algorithm::Hable;
            Ok(())
        })
        .map_err(failed)?;
        app.layout_state().set_control_bar_position_horizontal(0.45);
        app.invoke_layout_settings_changed();
        app.sidebar_state()
            .set_trailing_sidebar_width(app.sidebar_state().get_trailing_sidebar_width() + 8.0);
        app.invoke_sidebar_resize_finished();
        check_preferences()?;
        self.checks.push("preference_writers_preserve_settings");
        app.menu_actions().invoke_adjust_volume(-5.0);
        self.checks.push("playing_native_video_and_audio_menu");
        self.wait_for(Stage::WaitForVolume);
        Ok(false)
    }

    /// Try again on a later tick, or report `error` once the limit has passed.
    fn keep_waiting(&mut self, error: PlatformError) -> Result<bool, PlatformError> {
        let due = *self
            .settle_due
            .get_or_insert_with(|| Instant::now() + SETTLE_LIMIT);
        if Instant::now() < due {
            Ok(false)
        } else {
            Err(error)
        }
    }

    fn wait_for(&mut self, next: Stage) {
        self.stage = next;
        self.next = Instant::now() + Duration::from_millis(600);
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "Encoding an already constructed JSON value to memory is infallible"
)]
pub(crate) fn start<P: Probe>(app: &PlayerWindow, probe: P) -> Option<SmokeRun> {
    let output = PathBuf::from(std::env::var_os("RIINA_GUI_SMOKE_REPORT")?);
    if !output.is_absolute() {
        crate::diagnostics::warn!("GUI smoke report must be absolute");
        // Shutdown may already have ended the event loop.
        let _ = slint::quit_event_loop();
        return None;
    }
    let weak = app.as_weak();
    let timer = RepeatingTimer::default();
    let mut run = Runner::new(probe);
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(100),
        move || {
            let Some(app) = weak.upgrade().filter(|_| run.probe.is_live()) else {
                return;
            };
            if Instant::now() < run.next {
                return;
            }
            let result = match run.tick(&app) {
                Ok(false) => return,
                Ok(true) => Ok(()),
                Err(error) => Err(error.to_string()),
            };
            let report = serde_json::json!({
                "success": result.is_ok(), "error": result.err(), "checks": run.checks,
                "executable": std::env::current_exe().ok(), "pid": std::process::id(),
                "title": app.get_window_title().as_str(), "physical_display_verified": false,
                "elapsed_ms": run.started.elapsed().as_millis(),
            });
            if let Err(error) = std::fs::write(&output, serde_json::to_vec_pretty(&report).unwrap())
            {
                crate::diagnostics::warn!("Could not save GUI smoke evidence: {error}");
            }
            // The runner checks process exit separately: a stalled decoder shutdown
            // must fail even when all playback and controls checks completed.
            app.menu_actions().invoke_quit_riina();
        },
    );
    Some(SmokeRun { _timer: timer })
}

/// Press `key` without modifiers through the active key-binding profile.
fn dispatch_key(app: &PlayerWindow, key: slint::platform::Key) -> bool {
    app.control_actions()
        .invoke_dispatch_key_binding(key.into(), false, false, false, false, false)
}

fn check_preferences() -> Result<(), PlatformError> {
    let path = crate::platform::preferences_path().map_err(failed)?;
    let saved = crate::preference_load::read_valid(&path)
        .map_err(failed)?
        .ok_or_else(|| failed("Preferences were not saved"))?;
    if saved.video_threads != 7
        || saved.load_icc_profile
        || saved.audio.audio_threads != 3
        || saved.network.user_agent != "Riina GUI smoke"
        || saved.hdr_tone_mapping.algorithm != riina_core::hdr_preferences::Algorithm::Hable
    {
        return Err(failed(
            "Layout or sidebar persistence overwrote other preferences",
        ));
    }
    Ok(())
}
