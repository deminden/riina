//! Project the active key profile into desktop media actions.
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use crate::PlayerWindow;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use crate::key_binding_preferences::{Bindings, mappings_for};
#[cfg(any(target_os = "macos", target_os = "windows", test))]
use riina_core::key_bindings::{ActionKind, Mapping};
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
use slint::ComponentHandle;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(in crate::platform) fn dispatch_system_media_key(app: &PlayerWindow, key: &str) -> bool {
    app.global::<riina_ui::PlayerControlActions>()
        .invoke_dispatch_key_binding(key.into(), false, false, false, false, false)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(super) fn step_remote_playlist(
    app: &PlayerWindow,
    sender: &riina_mpv::CommandSender,
    generation: u64,
    direction: riina_core::playlist::Direction,
) {
    use riina_core::{Command, playlist::Direction};

    let controls = app.global::<riina_ui::PlayerControlActions>();
    let key = match direction {
        Direction::Next => "NEXT",
        Direction::Previous => "PREV",
    };
    if controls.invoke_dispatch_remapped_media_step(key.into()) {
        return;
    }
    controls.invoke_activity();
    if let Err(error) = crate::player::playlist_edits::submit_for_media(
        app,
        sender,
        generation,
        Command::StepPlaylistPreservingPause(direction),
    ) {
        crate::diagnostics::report(app, error);
    }
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub(crate) fn preferred_system_skip_interval(mapping: Option<&Mapping>) -> Option<f64> {
    let Some(mapping) = mapping else {
        return Some(15.0);
    };
    if mapping.kind != ActionKind::Mpv {
        return None;
    }
    let commands = riina_core::key_bindings::mpv_action_commands(&mapping.action).ok()?;
    if commands.len() != 1 || commands[0].first().map(String::as_str) != Some("seek") {
        return None;
    }
    let command = &commands[0];
    let target = command.get(1)?.parse::<f64>().ok()?;
    if !target.is_finite() {
        return None;
    }
    if command.get(2).is_some_and(|flags| {
        !flags
            .split('+')
            .all(|flag| matches!(flag, "exact" | "keyframes" | "relative"))
    }) {
        return None;
    }
    Some(target.abs())
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(super) fn system_skip_intervals_for_profile(profile: &str) -> (Option<f64>, Option<f64>) {
    let Ok(mappings) = mappings_for(profile) else {
        return (None, None);
    };
    let mappings = Bindings::new(mappings);
    let interval_for = |key| preferred_system_skip_interval(mappings.get(key));
    (interval_for("FORWARD"), interval_for("REWIND"))
}

#[cfg(all(test, any(target_os = "linux", target_os = "windows")))]
mod tests {
    use super::*;
    use riina_core::{Command, playlist::Direction};
    use riina_mpv::CommandSender;
    use riina_ui::PlayerControlActions;
    use std::sync::mpsc::TryRecvError;

    #[test]
    fn desktop_steps_preserve_pause_unless_the_profile_remaps_the_key() {
        i_slint_backend_testing::init_no_event_loop();
        let player = PlayerWindow::new().unwrap();
        let (sender, engine) = CommandSender::recording(4);
        step_remote_playlist(&player, &sender, 7, Direction::Previous);
        assert_eq!(
            engine.commands.try_recv(),
            Ok(Command::StepPlaylistPreservingPause(Direction::Previous))
        );

        player
            .global::<PlayerControlActions>()
            .on_dispatch_remapped_media_step(|key| key == "PREV");
        step_remote_playlist(&player, &sender, 7, Direction::Previous);
        assert_eq!(engine.commands.try_recv(), Err(TryRecvError::Empty));
    }
}
