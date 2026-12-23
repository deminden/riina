//! Source identity, user intent and display capability jointly own HDR output.
use crate::PlayerWindow;
use crate::ui_binding::bind;
use riina_core::{Command, color_output::DisplayColor};
use std::{cell::Cell, rc::Rc};

pub(super) fn install(app: &PlayerWindow, send: impl Fn(Command) -> Result<(), String> + 'static) {
    let send = Rc::new(send);
    let requested = Rc::new(Cell::new(
        app.player_preferences().get_default_hdr_mode_enabled(),
    ));
    let request = requested.clone();
    let player = send.clone();
    bind!(window(app), app, on_refresh_hdr_output, [], |app| {
        apply(&app, request.get(), player.as_ref());
    });
    let request = requested.clone();
    bind!(window(app), app, on_reset_hdr_output, [], |app| {
        request.set(app.player_preferences().get_default_hdr_mode_enabled());
        app.invoke_refresh_hdr_output();
    });
    bind!(
        window(app),
        app.sidebar_actions(),
        on_set_hdr_enabled,
        [],
        |app, enabled| {
            let video = app.playback_video();
            if !video.get_hdr_source_detected() || (enabled && !video.get_hdr_display_active()) {
                crate::diagnostics::notice(
                    &app,
                    "HDR needs an HDR source and an HDR-enabled display",
                );
                return;
            }
            if apply(&app, enabled, send.as_ref()) {
                requested.set(enabled);
                app.control_actions().invoke_activity();
            }
        }
    );
}

fn apply(
    app: &PlayerWindow,
    requested: bool,
    send: &impl Fn(Command) -> Result<(), String>,
) -> bool {
    let video = app.playback_video();
    let enabled = requested && video.get_hdr_source_detected() && video.get_hdr_display_active();
    let output = crate::platform::video_materials::color_output(app, requested);
    match send(Command::SetColorOutput(output)) {
        Ok(()) => {
            video.set_hdr_enabled(enabled);
            true
        }
        Err(error) => {
            crate::diagnostics::report(
                app,
                format!("Could not apply the HDR output preference: {error}"),
            );
            false
        }
    }
}

pub(super) fn initialize_display(
    app: &PlayerWindow,
    prefs: &riina_core::Preferences,
    native: Option<&crate::platform::NativePresentation>,
) {
    let video = app.playback_video();
    video.set_hdr_enabled(prefs.hdr_enabled);
    app.player_preferences()
        .set_default_hdr_mode_enabled(prefs.hdr_enabled);
    app.player_preferences()
        .set_load_icc_profile(prefs.load_icc_profile);
    crate::platform::video_materials::set_display_color(
        app,
        native.map_or(DisplayColor::Unmanaged, |presentation| {
            presentation.display_color()
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::update_display_color;
    use riina_core::{ColorOutput, color_output::Surface};
    use std::cell::RefCell;

    #[test]
    fn display_changes_choose_who_converts_colors() {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        app.player_preferences().set_load_icc_profile(true);
        app.set_native_video(true);
        let commands = Rc::new(RefCell::new(Vec::new()));
        let observed = commands.clone();
        install(&app, move |command| {
            observed.borrow_mut().push(command);
            Ok(())
        });
        let displays = [
            DisplayColor::Managed,
            DisplayColor::Hdr,
            DisplayColor::Unmanaged,
        ];
        for color in displays {
            update_display_color(&app, color);
            update_display_color(&app, color);
        }
        app.set_native_video(false);
        app.invoke_refresh_hdr_output();
        let expected = displays
            .map(Surface::Native)
            .into_iter()
            .chain([Surface::Shared])
            .map(|surface| {
                Command::SetColorOutput(ColorOutput {
                    surface,
                    load_icc_profile: true,
                    hdr: surface == Surface::Native(DisplayColor::Hdr),
                })
            });
        assert!(commands.borrow().iter().cloned().eq(expected));
    }

    #[test]
    fn paused_hdr_video_resets_output_when_desktop_changes_to_sdr_and_restores_intent() {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        app.player_preferences().set_default_hdr_mode_enabled(true);
        let video = app.playback_video();
        video.set_hdr_source_detected(true);
        app.set_paused(true);
        app.player_preferences().set_load_icc_profile(false);
        let commands = Rc::new(RefCell::new(Vec::new()));
        let observed = commands.clone();
        install(&app, move |command| {
            observed.borrow_mut().push(command);
            Ok(())
        });
        update_display_color(&app, DisplayColor::Hdr);
        assert!(video.get_hdr_enabled());
        update_display_color(&app, DisplayColor::Unmanaged);
        assert!(!video.get_hdr_enabled());
        update_display_color(&app, DisplayColor::Unmanaged);
        update_display_color(&app, DisplayColor::Hdr);
        let modes: Vec<_> = commands
            .borrow()
            .iter()
            .map(|command| match command {
                Command::SetColorOutput(output) => {
                    assert!(!output.load_icc_profile);
                    output.hdr
                }
                _ => panic!("Unexpected command"),
            })
            .collect();
        assert_eq!(modes, [true, false, true]);
    }

    #[test]
    fn manual_disable_survives_display_changes_until_the_next_file() {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        app.player_preferences().set_default_hdr_mode_enabled(true);
        let video = app.playback_video();
        video.set_hdr_source_detected(true);
        install(&app, |_| Ok(()));
        update_display_color(&app, DisplayColor::Hdr);
        app.sidebar_actions().invoke_set_hdr_enabled(false);
        update_display_color(&app, DisplayColor::Unmanaged);
        update_display_color(&app, DisplayColor::Hdr);
        assert!(!video.get_hdr_enabled());
        app.invoke_reset_hdr_output();
        assert!(video.get_hdr_enabled());
        video.set_hdr_source_detected(false);
        app.invoke_refresh_hdr_output();
        assert!(!video.get_hdr_enabled());
    }

    #[test]
    fn sdr_display_cannot_enable_hdr_and_failed_updates_keep_confirmed_state() {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        let video = app.playback_video();
        video.set_hdr_enabled(false);
        video.set_hdr_source_detected(true);
        app.player_preferences().set_default_hdr_mode_enabled(true);
        install(&app, |_| Err("engine closed".into()));
        app.sidebar_actions().invoke_set_hdr_enabled(true);
        assert!(!video.get_hdr_enabled());
        update_display_color(&app, DisplayColor::Hdr);
        assert!(!video.get_hdr_enabled());
        assert!(app.get_status().contains("engine closed"));
    }
}
