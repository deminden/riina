use super::{PlayerContext, bind, chapters, playlist_subtitles::Assignments};
use crate::{PlayerWindow, localized_number};
use riina_core::Command;
use riina_core::speed_controls::{self, SpeedInputError};
use riina_mpv::CommandSender;
use riina_ui::{PlayerMenuActions, QuickSettingsEdit};
use slint::ComponentHandle;

pub(super) fn install_seek(app: &PlayerWindow, command_sender: &CommandSender) {
    for absolute in [true, false] {
        let player = command_sender.clone();
        let weak = app.as_weak();
        let seek = move |seconds: f32| {
            if let Some(app) = weak.upgrade() {
                app.global::<riina_ui::PlayerControlActions>()
                    .invoke_activity();
            }
            if let Err(error) = player.send(Command::Seek {
                seconds: seconds as f64,
                absolute,
            }) && let Some(app) = weak.upgrade()
            {
                crate::diagnostics::report(&app, error);
            }
        };
        if absolute {
            app.global::<PlayerMenuActions>().on_seek(seek);
        } else {
            app.global::<PlayerMenuActions>().on_seek_relative(seek);
        }
    }
}

pub(super) fn install_relative_speed(app: &PlayerWindow, command_sender: &CommandSender) {
    let speed_player = command_sender.clone();
    let weak = app.as_weak();
    app.global::<PlayerMenuActions>().on_speed(move |factor| {
        if let Some(app) = weak.upgrade() {
            app.global::<riina_ui::PlayerControlActions>()
                .invoke_activity();
        }
        if let Err(error) = speed_player.send(Command::MultiplySpeed(factor as f64))
            && let Some(app) = weak.upgrade()
        {
            crate::diagnostics::report(&app, error);
        }
    });
}

pub(super) fn install_pause(app: &PlayerWindow, context: &PlayerContext) {
    // mpv owns the latest pause state, including transitions the UI has not observed yet.
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_toggle_pause,
        |ctx| {
            let Some(app) = ctx.app() else { return };
            app.global::<riina_ui::PlayerControlActions>()
                .invoke_activity();
            if let Err(error) = ctx.commands().toggle_pause() {
                ctx.report(error);
            }
        }
    );
    bind!(
        context,
        app.global::<riina_ui::PlayerControlActions>(),
        on_set_paused,
        |ctx, paused| {
            let Some(app) = ctx.app() else { return };
            app.global::<riina_ui::PlayerControlActions>()
                .invoke_activity();
            ctx.send(Command::SetPaused(paused));
        }
    );
}

pub(super) fn install_stop_and_steps(
    app: &PlayerWindow,
    context: &PlayerContext,
    subtitle_assignments: Assignments,
) {
    bind!(context, app.global::<PlayerMenuActions>(), on_stop, |ctx| {
        let Some(app) = ctx.app() else { return };
        app.global::<riina_ui::PlayerControlActions>()
            .invoke_activity();
        subtitle_assignments.reset();
        let command = crate::media_open::stop_command(&app);
        ctx.send_with_osd(command, crate::video_osd::ActionFeedback::Stop, true);
    });
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_frame_step,
        Command::FrameStep
    );
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_frame_back_step,
        Command::FrameBackStep
    );
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_adjust_chapter,
        |ctx, direction| chapters::adjust(&ctx, direction)
    );
    bind!(
        context,
        app.global::<riina_ui::PlayerControlActions>(),
        on_subtitle_seek,
        |ctx, direction| {
            ctx.activity();
            ctx.send(Command::SubtitleSeek(direction));
        }
    );
}

pub(super) fn install_speed(app: &PlayerWindow, context: &PlayerContext) {
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_reset_speed,
        Command::Speed(1.0)
    );
    bind!(
        context,
        app.global::<riina_ui::PlayerSidebarActions>(),
        on_set_speed_slider,
        |ctx, position| {
            if let Some(app) = ctx.app() {
                app.global::<riina_ui::PlayerControlActions>()
                    .invoke_activity();
                match speed_controls::from_slider(position.into()) {
                    Ok(command) => ctx.send(command),
                    Err(error) => ctx.report(error.to_string()),
                }
            }
        }
    );
    bind!(
        context,
        app.global::<riina_ui::PlayerSidebarActions>(),
        on_set_speed_text,
        |ctx, text| {
            let Some(app) = ctx.app() else {
                return QuickSettingsEdit::default();
            };
            app.global::<riina_ui::PlayerControlActions>()
                .invoke_activity();
            let result = localized_number::normalize_entry(text.as_str())
                .ok_or(SpeedInputError::InvalidNumber)
                .and_then(|normalized| speed_controls::parse_speed(&normalized))
                .map_err(|error| error.to_string())
                .and_then(|speed| {
                    ctx.commands()
                        .send(Command::Speed(speed))
                        .map(|()| speed)
                        .map_err(String::from)
                });
            match result {
                Ok(speed) => QuickSettingsEdit {
                    accepted: true,
                    display_text: localized_number::format_up_to_six_decimals(speed).into(),
                },
                Err(error) => {
                    ctx.report(error);
                    QuickSettingsEdit::default()
                }
            }
        }
    );
}

pub(super) fn install_loops(app: &PlayerWindow, context: &PlayerContext) {
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_cycle_ab_loop,
        Command::CycleAbLoop
    );
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_toggle_file_loop,
        Command::ToggleFileLoop
    );
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_toggle_file_repeat,
        Command::ToggleLoopMode(riina_core::LoopMode::File)
    );
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_toggle_playlist_repeat,
        Command::ToggleLoopMode(riina_core::LoopMode::Playlist)
    );
}
