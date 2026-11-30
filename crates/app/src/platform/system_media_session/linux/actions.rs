//! Dispatch Linux media-controller operations through the active player.
use super::interface::{Operation, WindowAction};
use crate::{PlaybackStore, PlayerWindow, player::playlist_edits};
use riina_core::{Command, playlist::Direction, sync::lock};
use riina_mpv::CommandSender;
use riina_ui::{PlayerControlActions, PlayerMenuActions, PlayerPreferences};
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};

pub(super) fn apply_window(app: &PlayerWindow, action: WindowAction) {
    match action {
        WindowAction::Raise => {
            let _ = crate::platform::show_window(app);
            app.window().with_winit_window(|window| {
                window.set_minimized(false);
                window.focus_window();
            });
        }
        WindowAction::Fullscreen(active) => app
            .global::<PlayerMenuActions>()
            .invoke_request_fullscreen(active),
    }
}

pub(super) fn apply(
    app: &PlayerWindow,
    latest: &PlaybackStore,
    sender: &CommandSender,
    generation: u64,
    operation: Operation,
) {
    let controls = app.global::<PlayerControlActions>();
    let menu = app.global::<PlayerMenuActions>();
    if let Some(key) = transport_key(&operation)
        && super::super::key_actions::dispatch_system_media_key(app, key)
    {
        return;
    }
    match operation {
        Operation::Play => controls.invoke_set_paused(false),
        Operation::Pause => controls.invoke_set_paused(true),
        Operation::PlayPause => menu.invoke_toggle_pause(),
        Operation::Stop => menu.invoke_stop(),
        Operation::Next => step(app, sender, generation, Direction::Next),
        Operation::Previous => step(app, sender, generation, Direction::Previous),
        Operation::Seek(offset) => seek(app, latest, sender, generation, offset),
        Operation::Position(position) => seek_to(app, sender, generation, position as f64 / 1e6),
        Operation::SelectTrack(id) => {
            submit_playlist(app, sender, generation, Command::SelectPlaylistId(id))
        }
        Operation::RemoveTrack(id) => {
            submit_playlist(app, sender, generation, Command::RemovePlaylistId(id))
        }
        Operation::AddTrack {
            path,
            after_id,
            make_current,
        } => submit_playlist(
            app,
            sender,
            generation,
            Command::InsertPlaylistTrack {
                path,
                after_id,
                make_current,
            },
        ),
        Operation::Loop(mode) => submit(app, sender, Command::SetLoopMode(mode)),
        Operation::Rate(rate) => submit(app, sender, Command::Speed(rate)),
        Operation::Shuffle(value) => {
            submit_playlist(app, sender, generation, Command::SetPlaylistShuffle(value))
        }
        Operation::Volume(value) => {
            let boost = app.global::<PlayerPreferences>().get_volume_boost();
            let volume = (value * 100.0).min(if boost { 200.0 } else { 100.0 });
            controls.invoke_set_volume(volume as f32);
            if volume > 0.0 && lock(latest).muted {
                submit(app, sender, Command::SetMuted(false));
            }
        }
    }
}

fn transport_key(operation: &Operation) -> Option<&'static str> {
    match operation {
        Operation::Play => Some("PLAYONLY"),
        Operation::Pause => Some("PAUSEONLY"),
        Operation::PlayPause => Some("PLAYPAUSE"),
        Operation::Stop => Some("STOP"),
        _ => None,
    }
}

fn step(app: &PlayerWindow, sender: &CommandSender, generation: u64, direction: Direction) {
    let controls = app.global::<PlayerControlActions>();
    let key = match direction {
        Direction::Next => "NEXT",
        Direction::Previous => "PREV",
    };
    if !controls.invoke_dispatch_remapped_media_step(key.into()) {
        controls.invoke_activity();
        submit_playlist(
            app,
            sender,
            generation,
            Command::StepPlaylistPreservingPause(direction),
        );
    }
}

fn seek(
    app: &PlayerWindow,
    latest: &PlaybackStore,
    sender: &CommandSender,
    generation: u64,
    offset: i64,
) {
    let (target, beyond_end) = {
        let state = lock(latest);
        if !state.seekable || state.generation != generation {
            return;
        }
        let target = state.position.unwrap_or(0.0) + offset as f64 / 1e6;
        (
            target,
            state.duration.is_some_and(|duration| target > duration),
        )
    };
    if beyond_end {
        submit_playlist(
            app,
            sender,
            generation,
            Command::StepPlaylistPreservingPause(Direction::Next),
        );
    } else {
        seek_to(app, sender, generation, target.max(0.0));
    }
}

fn seek_to(app: &PlayerWindow, sender: &CommandSender, generation: u64, seconds: f64) {
    app.global::<PlayerControlActions>().invoke_activity();
    if let Err(error) = sender.send_for_media(
        generation,
        Command::Seek {
            seconds,
            absolute: true,
        },
    ) {
        crate::diagnostics::report(app, error);
    }
}

fn submit_playlist(app: &PlayerWindow, sender: &CommandSender, generation: u64, command: Command) {
    if let Err(error) = playlist_edits::submit_for_media(app, sender, generation, command) {
        crate::diagnostics::report(app, error);
    }
}

fn submit(app: &PlayerWindow, sender: &CommandSender, command: Command) {
    if let Err(error) = sender.send(command) {
        crate::diagnostics::report(app, error);
    }
}
