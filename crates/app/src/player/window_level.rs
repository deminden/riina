//! A stored playback policy can change the main player's temporary pin.
use crate::PlayerWindow;
use riina_core::{Command, Phase, Playback};
use riina_mpv::CommandSender;
use riina_ui::{PlayerLayoutState, PlayerPreferences};
use slint::ComponentHandle;

pub(crate) fn request(app: &PlayerWindow, on_top: Option<bool>) {
    if is_windowed(app) {
        let layout = app.global::<PlayerLayoutState>();
        layout.invoke_set_window_on_top(on_top.unwrap_or_else(|| !layout.get_window_on_top()));
    }
}

pub(in crate::player) fn connect(app: &PlayerWindow, sender: CommandSender) {
    let owner = app.as_weak();
    app.global::<PlayerLayoutState>()
        .on_request_main_window_on_top(move |on_top| {
            let Some(app) = owner.upgrade() else { return };
            match sender.send(Command::SetWindowOnTop(on_top)) {
                Ok(()) => app
                    .global::<PlayerLayoutState>()
                    .set_main_window_on_top(on_top),
                Err(error) => crate::diagnostics::report(&app, error),
            }
        });
}

pub(crate) fn apply_preference(app: &PlayerWindow, enabled: bool) {
    let preferences = app.global::<PlayerPreferences>();
    if preferences.get_always_float_on_top() == enabled {
        return;
    }
    preferences.set_always_float_on_top(enabled);
    if app.get_loaded() && !app.get_paused() {
        let layout = app.global::<PlayerLayoutState>();
        layout.invoke_request_main_window_on_top(enabled);
        if layout.get_music_window_level_initialized() {
            layout.set_music_window_on_top(enabled);
        }
    }
}

pub(in crate::player) fn observe(
    app: &PlayerWindow,
    current: &Playback,
    previous: Option<&Playback>,
) {
    let layout = app.global::<PlayerLayoutState>();
    if app.global::<PlayerPreferences>().get_always_float_on_top()
        && let Some(level @ (_, on_top)) = automatic_level(current)
        && previous.and_then(automatic_level) != Some(level)
    {
        if layout.get_main_window_on_top() != on_top || current.window_on_top != Some(on_top) {
            layout.invoke_request_main_window_on_top(on_top);
        }
    } else if is_windowed(app)
        && current.phase.has_loaded_file()
        && let Some(on_top) = current.window_on_top
        && previous.is_none_or(|old| {
            old.generation != current.generation
                || !old.phase.has_loaded_file()
                || old.window_on_top != Some(on_top)
        })
    {
        // A native property event has already changed libmpv. Project it only
        // onto the main player, leaving the compact player's pin independent.
        layout.set_main_window_on_top(on_top);
    }
}

fn is_windowed(app: &PlayerWindow) -> bool {
    !app.get_fullscreen() && !app.get_entering_fullscreen()
}

fn automatic_level(state: &Playback) -> Option<(u64, bool)> {
    state.phase.has_loaded_file().then_some((
        state.generation,
        !state.paused && state.phase != Phase::Ended,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_ui::PlayerMusicModeState;

    #[test]
    fn engine_pin_projects_after_load_and_leaves_music_and_fullscreen_alone()
    -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        let layout = app.global::<PlayerLayoutState>();
        let music = app.global::<PlayerMusicModeState>();
        let (sender, engine) = CommandSender::recording(4);
        connect(&app, sender);
        let loading = Playback {
            generation: 1,
            window_on_top: Some(true),
            phase: Phase::Loading,
            ..Default::default()
        };
        let pinned = Playback {
            phase: Phase::Paused,
            paused: true,
            ..loading.clone()
        };
        let unpinned = Playback {
            window_on_top: Some(false),
            ..pinned.clone()
        };
        observe(&app, &loading, None);
        assert!(!app.get_native_window_on_top());
        observe(&app, &pinned, Some(&loading));
        assert!(app.get_native_window_on_top());

        app.set_fullscreen(true);
        observe(&app, &unpinned, Some(&pinned));
        assert!(layout.get_main_window_on_top());
        app.set_fullscreen(false);
        observe(&app, &unpinned, Some(&unpinned));
        assert!(app.get_native_window_on_top());

        layout.invoke_initialize_music_window_level(false);
        music.set_music_mode(true);
        request(&app, Some(true));
        observe(&app, &pinned, Some(&unpinned));
        observe(&app, &unpinned, Some(&pinned));
        assert!(app.get_native_window_on_top());
        assert!(!layout.get_main_window_on_top());
        assert_eq!(
            engine.commands.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        );

        music.set_music_mode(false);
        request(&app, None);
        request(&app, None);
        assert_eq!(
            engine.commands.try_recv(),
            Ok(Command::SetWindowOnTop(true))
        );
        assert_eq!(
            engine.commands.try_recv(),
            Ok(Command::SetWindowOnTop(false))
        );
        assert!(!app.get_native_window_on_top());
        Ok(())
    }

    #[test]
    fn automatic_float_follows_loaded_playback_edges() -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        apply_preference(&app, true);
        let paused = Playback {
            generation: 1,
            paused: true,
            phase: Phase::Paused,
            ..Default::default()
        };
        let playing = Playback {
            paused: false,
            phase: Phase::Playing,
            ..paused.clone()
        };
        observe(&app, &paused, None);
        assert!(!app.get_native_window_on_top());

        request(&app, Some(true));
        observe(&app, &paused, Some(&paused));
        assert!(app.get_native_window_on_top());
        observe(&app, &playing, Some(&paused));
        assert!(app.get_native_window_on_top());
        observe(&app, &paused, Some(&playing));
        assert!(!app.get_native_window_on_top());

        request(&app, Some(true));
        let next = Playback {
            generation: 2,
            ..paused.clone()
        };
        observe(&app, &next, Some(&paused));
        assert!(!app.get_native_window_on_top());
        Ok(())
    }

    #[test]
    fn player_pins_do_not_change_settings_or_leak_between_presentations()
    -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        let layout = app.global::<PlayerLayoutState>();
        let music = app.global::<PlayerMusicModeState>();
        request(&app, Some(true));
        assert!(!app.global::<PlayerPreferences>().get_always_float_on_top());
        assert!(app.get_native_window_on_top());

        app.set_fullscreen(true);
        request(&app, Some(false));
        assert!(!app.get_native_window_on_top());
        app.set_fullscreen(false);
        assert!(app.get_native_window_on_top());

        music.set_music_mode(true);
        layout.invoke_initialize_music_window_level(false);
        assert!(!app.get_native_window_on_top());
        request(&app, Some(true));
        music.set_music_mode(false);
        request(&app, Some(false));
        music.set_music_mode(true);
        assert!(app.get_native_window_on_top());

        app.set_loaded(true);
        app.set_paused(false);
        apply_preference(&app, true);
        assert!(layout.get_main_window_on_top() && layout.get_music_window_on_top());
        apply_preference(&app, false);
        assert!(!layout.get_main_window_on_top() && !layout.get_music_window_on_top());
        Ok(())
    }
}
