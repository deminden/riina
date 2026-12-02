//! Show and fade the controller at the owning player's pointer boundary.
use crate::{NativeVideoHost, PlayerWindow, platform};
use riina_ui::{
    PlayerControlActions, PlayerControlsState, PlayerCropState, PlayerDialogState,
    PlayerMusicModeState, PlayerPreferences, PlaylistPluginPopupState,
};
use slint::{ComponentHandle, Weak, Window, winit_030::winit::event::WindowEvent};

enum Boundary {
    Entered,
    Departed,
}

pub(super) fn observe(
    app: &Weak<PlayerWindow>,
    native_host: Option<&Weak<NativeVideoHost>>,
    window: &Window,
    event: &WindowEvent,
) {
    let boundary = match event {
        WindowEvent::CursorEntered { .. } => Boundary::Entered,
        WindowEvent::CursorLeft { .. } if cursor_left_player(window, native_host) => {
            Boundary::Departed
        }
        _ => return,
    };
    if let Some(app) = app.upgrade() {
        change_visibility(&app, boundary);
    }
}

fn cursor_left_player(window: &Window, native_host: Option<&Weak<NativeVideoHost>>) -> bool {
    #[cfg(target_os = "linux")]
    if platform::is_wayland_window(window) {
        // The compositor routes enter and leave for the whole client surface.
        return true;
    }
    // On the other desktops, moving into a child surface can also send leave.
    // Check the window and its separate native video host before fading.
    platform::cursor_in_client(window) == Some(false)
        && !native_host
            .and_then(Weak::upgrade)
            .is_some_and(|host| platform::cursor_in_client(host.window()) != Some(false))
}

fn change_visibility(app: &PlayerWindow, boundary: Boundary) {
    let dialog = app.global::<PlayerDialogState>();
    let controls = app.global::<PlayerControlsState>();
    // Leaving fades the chrome without hiding the desktop pointer.
    controls.set_pointer_outside_player(matches!(boundary, Boundary::Departed));
    if !app.get_loaded()
        || app.get_picture_in_picture_active()
        || app.global::<PlayerMusicModeState>().get_music_mode()
        || app.global::<PlayerCropState>().get_crop_editing()
        || controls.get_plugin_ui_disabled()
        || dialog.get_dialog_open()
        || dialog.get_plugin_interaction_visible()
        || app.global::<PlaylistPluginPopupState>().get_shown()
    {
        return;
    }
    match boundary {
        Boundary::Entered => app.global::<PlayerControlActions>().invoke_activity(),
        Boundary::Departed => {
            if app
                .global::<PlayerPreferences>()
                .get_control_auto_hide_enabled()
                && !controls.get_control_bar_interaction_held()
            {
                controls.set_controls_visible(false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player_ui::feedback::install_controls_deadline;
    use std::time::Duration;

    #[test]
    fn leaving_the_player_fades_the_controller_and_entering_renews_its_time()
    -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        app.set_loaded(true);
        app.set_paused(true);
        let preferences = app.global::<PlayerPreferences>();
        preferences.set_control_auto_hide_enabled(true);
        preferences.set_control_auto_hide_timeout_secs(2.0);
        install_controls_deadline(&app);
        let controls = app.global::<PlayerControlsState>();
        let dialog = app.global::<PlayerDialogState>();
        let enter = || change_visibility(&app, Boundary::Entered);
        let leave = || change_visibility(&app, Boundary::Departed);
        let advance = |milliseconds| {
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(milliseconds));
        };

        enter();
        advance(1200);
        leave();
        assert!(!controls.get_controls_visible());
        assert!(controls.get_cursor_visible());
        enter();
        advance(1000);
        assert!(controls.get_controls_visible());
        advance(1100);
        assert!(!controls.get_controls_visible());
        assert!(!controls.get_cursor_visible());
        assert!(app.get_paused());

        enter();
        controls.set_control_bar_dragging(true);
        leave();
        assert!(controls.get_controls_visible());
        controls.set_control_bar_dragging(false);
        dialog.set_dialog_open(true);
        leave();
        assert!(controls.get_controls_visible());
        dialog.set_dialog_open(false);
        preferences.set_control_auto_hide_enabled(false);
        leave();
        assert!(controls.get_controls_visible());
        Ok(())
    }
}
