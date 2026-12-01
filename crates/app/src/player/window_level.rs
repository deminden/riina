//! A stored playback policy can change the main player's temporary pin.
use crate::PlayerWindow;
use riina_core::{Phase, Playback};
use riina_ui::{PlayerLayoutState, PlayerPreferences};
use slint::ComponentHandle;

pub(crate) fn request(app: &PlayerWindow, on_top: Option<bool>) {
    if !app.get_fullscreen() && !app.get_entering_fullscreen() {
        let layout = app.global::<PlayerLayoutState>();
        layout.invoke_set_window_on_top(on_top.unwrap_or_else(|| !layout.get_window_on_top()));
    }
}

pub(crate) fn apply_preference(app: &PlayerWindow, enabled: bool) {
    let preferences = app.global::<PlayerPreferences>();
    if preferences.get_always_float_on_top() == enabled {
        return;
    }
    preferences.set_always_float_on_top(enabled);
    if app.get_loaded() && !app.get_paused() {
        let layout = app.global::<PlayerLayoutState>();
        layout.set_main_window_on_top(enabled);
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
    if app.global::<PlayerPreferences>().get_always_float_on_top()
        && let Some(level) = automatic_level(current)
        && previous.and_then(automatic_level) != Some(level)
    {
        app.global::<PlayerLayoutState>()
            .set_main_window_on_top(level.1);
    }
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
