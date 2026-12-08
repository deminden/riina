//! Repeating timers started by auxiliary windows and playback stop again.
use super::{ApplicationServices, Harness, InitialMedia, drain_observations};
use riina_core::{Phase, Playback};
use std::{path::Path, time::Duration};

type TestResult = Result<(), Box<dyn std::error::Error>>;
/// A window name, how to open it and how to hide it.
type Window<'a> = (&'a str, &'a dyn Fn(), &'a dyn Fn());

pub(super) fn exercise_timer_leaks(profile: &Path) -> TestResult {
    let application = ApplicationServices::default();
    let harness = Harness::start_in_application(
        profile.join("timer-leaks/preferences.json"),
        false,
        InitialMedia::default(),
        application.clone(),
        None,
    )?;
    settle()?;
    let idle = running();
    assert!(idle.is_some(), "Debug builds count repeating timers");

    let menu = harness.app.menu_actions();
    let windows: [Window; 6] = [
        ("About", &|| menu.invoke_show_about(), &|| {
            application.about.hide()
        }),
        ("Log Viewer", &|| menu.invoke_show_log_viewer(), &|| {
            application.logs.hide();
        }),
        ("Inspector", &|| menu.invoke_show_inspector(), &|| {
            application.inspector.hide();
        }),
        ("History", &|| menu.invoke_show_playback_history(), &|| {
            application.history.hide();
        }),
        (
            "Video Filters",
            &|| menu.invoke_open_video_filters(),
            &|| {
                application.filters.hide();
            },
        ),
        (
            "Audio Filters",
            &|| menu.invoke_open_audio_filters(),
            &|| {
                application.filters.hide();
            },
        ),
    ];
    for (name, open, close) in windows {
        open();
        settle()?;
        assert!(running() > idle, "{name} refreshes while visible");
        close();
        settle()?;
        assert_eq!(running(), idle, "{name} left a repeating timer running");
    }

    harness.publish(Playback {
        generation: 1,
        phase: Phase::Playing,
        position: Some(1.0),
        duration: Some(60.0),
        ..Playback::default()
    })?;
    settle()?;
    harness.publish(Playback::default())?;
    settle()?;
    assert_eq!(
        running(),
        idle,
        "Stopping playback left a repeating timer running"
    );
    Ok(())
}

fn running() -> Option<usize> {
    crate::repeating_timer::active_count()
}

// Visible-window refreshes stop on their first tick after a programmatic hide.
fn settle() -> TestResult {
    drain_observations()?;
    i_slint_backend_testing::mock_elapsed_time(Duration::from_secs(5));
    drain_observations()?;
    i_slint_backend_testing::mock_elapsed_time(Duration::from_secs(5));
    drain_observations()
}
