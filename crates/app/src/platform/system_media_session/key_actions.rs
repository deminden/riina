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
#[derive(Clone, Copy, Debug)]
pub(crate) enum Transport {
    Play,
    Pause,
    #[cfg(any(target_os = "linux", target_os = "macos", test))]
    Toggle,
    Stop,
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
impl Transport {
    pub(in crate::platform) fn apply(self, app: &PlayerWindow) {
        use riina_ui::{PlayerControlActions, PlayerMenuActions};

        let key = match self {
            Self::Play => "PLAYONLY",
            Self::Pause => "PAUSEONLY",
            #[cfg(any(target_os = "linux", target_os = "macos", test))]
            Self::Toggle => "PLAYPAUSE",
            Self::Stop => "STOP",
        };
        if dispatch_system_media_key(app, key) {
            return;
        }
        match self {
            Self::Play | Self::Pause => app
                .global::<PlayerControlActions>()
                .invoke_set_paused(matches!(self, Self::Pause)),
            #[cfg(any(target_os = "linux", target_os = "macos", test))]
            Self::Toggle => app.global::<PlayerMenuActions>().invoke_toggle_pause(),
            Self::Stop => app.global::<PlayerMenuActions>().invoke_stop(),
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(in crate::platform) fn dispatch_system_media_key(app: &PlayerWindow, key: &str) -> bool {
    app.global::<riina_ui::PlayerControlActions>()
        .invoke_dispatch_key_binding(key.into(), false, false, false, false, false)
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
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

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(super) fn seek_remote_media(
    app: &PlayerWindow,
    sender: &riina_mpv::CommandSender,
    generation: u64,
    seconds: f64,
    absolute: bool,
) {
    use riina_core::{Command, control_preferences::SeekType};

    if !seconds.is_finite() || (absolute && seconds < 0.0) {
        return;
    }
    let command = if absolute {
        Command::Seek { seconds, absolute }
    } else {
        Command::SeekWithType {
            seconds,
            seek_type: SeekType::Exact,
        }
    };
    send_remote_command(app, sender, generation, command);
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(super) fn set_remote_speed(
    app: &PlayerWindow,
    sender: &riina_mpv::CommandSender,
    generation: u64,
    speed: f64,
) {
    if let Ok(speed) = riina_core::speed_controls::normalize_speed(speed) {
        send_remote_command(app, sender, generation, riina_core::Command::Speed(speed));
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(super) fn send_remote_command(
    app: &PlayerWindow,
    sender: &riina_mpv::CommandSender,
    generation: u64,
    command: riina_core::Command,
) {
    app.global::<riina_ui::PlayerControlActions>()
        .invoke_activity();
    if let Err(error) = sender.send_for_media(generation, command) {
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

#[cfg(all(
    test,
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
mod tests {
    use super::*;
    use riina_core::{Command, playlist::Direction};
    use riina_mpv::CommandSender;
    use riina_ui::{PlayerControlActions, PlayerMenuActions};
    use std::{cell::RefCell, rc::Rc, sync::mpsc::TryRecvError};

    #[test]
    fn desktop_transport_uses_profile_bindings_before_player_defaults() {
        i_slint_backend_testing::init_no_event_loop();
        let player = PlayerWindow::new().unwrap();
        let shortcuts = Rc::new(RefCell::new(Vec::new()));
        let input = shortcuts.clone();
        let actions = player.global::<PlayerControlActions>();
        actions.on_dispatch_key_binding(move |key, _, _, _, _, _| {
            input.borrow_mut().push(key.to_string());
            key == "PAUSEONLY"
        });
        let defaults = Rc::new(RefCell::new(Vec::new()));
        let transport = defaults.clone();
        actions.on_set_paused(move |paused| {
            transport
                .borrow_mut()
                .push(if paused { "pause" } else { "play" });
        });
        let menu = player.global::<PlayerMenuActions>();
        let transport = defaults.clone();
        menu.on_toggle_pause(move || transport.borrow_mut().push("toggle"));
        let transport = defaults.clone();
        menu.on_stop(move || transport.borrow_mut().push("stop"));

        for action in [
            Transport::Play,
            Transport::Pause,
            Transport::Toggle,
            Transport::Stop,
        ] {
            action.apply(&player);
        }
        assert_eq!(
            *shortcuts.borrow(),
            ["PLAYONLY", "PAUSEONLY", "PLAYPAUSE", "STOP"]
        );
        assert_eq!(*defaults.borrow(), ["play", "toggle", "stop"]);
    }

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

    #[test]
    fn desktop_seeks_keep_fractional_positions_and_exact_skip_intervals() {
        use riina_core::control_preferences::SeekType;

        i_slint_backend_testing::init_no_event_loop();
        let player = PlayerWindow::new().unwrap();
        let (sender, engine) = CommandSender::recording(4);
        let position = 12.345_678_9;
        seek_remote_media(&player, &sender, 7, position, true);
        seek_remote_media(&player, &sender, 7, -15.0, false);
        seek_remote_media(&player, &sender, 7, -1.0, true);
        seek_remote_media(&player, &sender, 7, f64::NAN, false);
        assert_eq!(
            engine.commands.try_recv(),
            Ok(Command::Seek {
                seconds: position,
                absolute: true
            })
        );
        assert_eq!(
            engine.commands.try_recv(),
            Ok(Command::SeekWithType {
                seconds: -15.0,
                seek_type: SeekType::Exact
            })
        );
        assert_eq!(engine.commands.try_recv(), Err(TryRecvError::Empty));
    }
}
