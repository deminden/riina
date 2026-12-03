//! Translate the focused player's system media commands into existing actions.
use super::super::key_actions::{
    dispatch_system_media_key, seek_remote_media, step_remote_playlist,
};
use crate::{PlayerWindow, platform::RemoteMediaAction as Action};
use riina_core::{Command, playlist::Direction};
use riina_mpv::CommandSender;
use riina_ui::{PlayerControlActions, PlayerMenuActions, PlayerSidebarActions};
use slint::ComponentHandle;

pub(super) fn apply(
    app: &PlayerWindow,
    action: Action,
    player: &CommandSender,
    generation: u64,
    seekable: bool,
) {
    match action {
        Action::Play => {
            if !dispatch_system_media_key(app, "PLAYONLY") {
                app.global::<PlayerControlActions>()
                    .invoke_set_paused(false);
            }
        }
        Action::Pause => {
            if !dispatch_system_media_key(app, "PAUSEONLY") {
                app.global::<PlayerControlActions>().invoke_set_paused(true);
            }
        }
        Action::Toggle => {
            if !dispatch_system_media_key(app, "PLAYPAUSE") {
                app.global::<PlayerMenuActions>().invoke_toggle_pause();
            }
        }
        Action::Stop => {
            if !dispatch_system_media_key(app, "STOP") {
                app.global::<PlayerMenuActions>().invoke_stop();
            }
        }
        Action::Next => {
            if app.invoke_profile_has_shortcut("NEXT".into()) {
                step_remote_playlist(app, player, generation, Direction::Next);
            } else {
                app.global::<PlayerMenuActions>().invoke_playlist_next();
            }
        }
        Action::Previous => {
            if app.invoke_profile_has_shortcut("PREV".into()) {
                step_remote_playlist(app, player, generation, Direction::Previous);
            } else {
                app.global::<PlayerMenuActions>().invoke_playlist_previous();
            }
        }
        Action::Forward(seconds) => {
            if !dispatch_system_media_key(app, "FORWARD") && seekable && seconds > 0.0 {
                seek_remote_media(app, player, generation, seconds, false);
            }
        }
        Action::Backward(seconds) => {
            if !dispatch_system_media_key(app, "REWIND") && seekable && seconds > 0.0 {
                seek_remote_media(app, player, generation, -seconds, false);
            }
        }
        Action::Position(seconds) if seekable => {
            seek_remote_media(app, player, generation, seconds, true);
        }
        Action::Position(_) => {}
        Action::Rate(rate) if rate.is_finite() && rate > 0.0 => {
            let _ = app
                .global::<PlayerSidebarActions>()
                .invoke_set_speed_text(rate.to_string().into());
        }
        Action::Rate(_) => {}
        Action::Repeat => {
            if let Err(error) = player.send(Command::CycleLoop) {
                crate::diagnostics::report(app, error);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};

    #[test]
    fn mapped_playlist_button_keeps_pause_and_unmapped_button_uses_the_menu_action() {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        let (sender, engine) = CommandSender::recording(4);
        let fallback_calls = Rc::new(Cell::new(0));
        let observed = fallback_calls.clone();
        app.global::<PlayerMenuActions>()
            .on_playlist_previous(move || observed.set(observed.get() + 1));
        apply(&app, Action::Previous, &sender, 7, true);
        assert_eq!(fallback_calls.get(), 1);

        app.on_profile_has_shortcut(|key| key == "PREV");
        apply(&app, Action::Previous, &sender, 7, true);
        assert_eq!(fallback_calls.get(), 1);
        assert_eq!(
            engine.commands.try_recv(),
            Ok(Command::StepPlaylistPreservingPause(Direction::Previous))
        );
    }
}
