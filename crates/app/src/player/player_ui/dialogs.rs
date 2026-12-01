use super::{PlayerContext, bind};
use crate::{
    NativeVideoHost, PlayerWindow,
    ui_dialogs::{self, Purpose, TrackFile},
};
use riina_core::{Command, Playback, TrackKind, osc_preferences::TimePrecision, sync::lock};
use riina_mpv::CommandSender;
use riina_ui::{PlayerDialogState, PlayerMenuActions, TrackAttachmentError};
use slint::ComponentHandle;
use std::{cell::Cell, rc::Rc};

pub(super) fn install_browse(
    app: &PlayerWindow,
    context: &PlayerContext,
    host: Option<slint::Weak<NativeVideoHost>>,
) {
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_browse_files,
        |ctx, category| {
            let Some(app) = ctx.app() else { return };
            let purpose = match category {
                1 => TrackFile::Audio.request(&app, ctx.playback()),
                2 => TrackFile::Subtitle.request(&app, ctx.playback()),
                4 => Some(Purpose::Playlist),
                5 => Some(Purpose::PlaylistFolders),
                _ => None,
            };
            if let Some(purpose) = purpose {
                ui_dialogs::open(&app, host.clone(), purpose, ctx.commands().clone(), None);
            }
        }
    );
}

pub(super) fn install_jump_time(app: &PlayerWindow, context: &PlayerContext) {
    let target = Rc::new(Cell::new(0));
    let opening = target.clone();
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_open_jump_time_dialog,
        |ctx| {
            let Some(app) = ctx.app() else { return };
            let dialog = app.global::<PlayerDialogState>();
            if dialog.get_dialog_open() || dialog.get_jump_time_dialog_visible() {
                return;
            }
            let state = lock(ctx.playback()).clone();
            if media_is_active(&state) {
                opening.set(state.generation);
                dialog.set_jump_time_draft(jump_draft(&state).into());
                dialog.set_jump_time_dialog_visible(true);
            }
        }
    );
    bind!(
        context,
        app.global::<PlayerDialogState>(),
        on_jump_to_time,
        |ctx, input| {
            let Some(app) = ctx.app() else { return };
            let dialog = app.global::<PlayerDialogState>();
            if !dialog.get_jump_time_dialog_visible() {
                return;
            }
            let generation = target.get();
            let state = lock(ctx.playback()).clone();
            if state.generation != generation || !media_is_active(&state) {
                dialog.invoke_close_jump_time();
                return;
            }
            let Some(seconds) = riina_core::time_input::parse_video_time(input.as_str()) else {
                dialog.set_jump_time_invalid(true);
                dialog.set_jump_time_error("".into());
                return;
            };
            ctx.activity();
            match ctx.commands().send_for_media(
                generation,
                Command::Seek {
                    seconds,
                    absolute: true,
                },
            ) {
                Ok(()) => dialog.invoke_close_jump_time(),
                Err(error) => {
                    dialog.set_jump_time_invalid(false);
                    dialog.set_jump_time_error(error.to_string().into());
                }
            }
        }
    );
}

fn media_is_active(state: &Playback) -> bool {
    state.phase.has_loaded_file() && !state.idle_active && !state.engine_shutdown
}

fn jump_draft(state: &Playback) -> String {
    state
        .timeline_position()
        .map_or_else(String::new, |position| {
            TimePrecision::Milliseconds.elapsed_label(Some(position))
        })
}

pub(super) fn update_track_attachment_error(
    app: &PlayerWindow,
    state: &Playback,
    previous: Option<&Playback>,
) {
    let dialogs = app.global::<PlayerDialogState>();
    if previous.is_some_and(|old| old.generation != state.generation) || !media_is_active(state) {
        dialogs.invoke_clear_track_errors();
    }
    let Some(failure) = state
        .track_attachment_failure
        .filter(|_| media_is_active(state))
    else {
        return;
    };
    if previous.is_none_or(|old| {
        old.generation != state.generation || old.track_attachment_failure != Some(failure)
    }) {
        dialogs.invoke_report_track_error(match failure.kind {
            TrackKind::Audio => TrackAttachmentError::Audio,
            TrackKind::Video => TrackAttachmentError::Video,
            TrackKind::Sub => TrackAttachmentError::Subtitle,
        });
    }
}

pub(super) fn install_playlist_url(app: &PlayerWindow, command_sender: &CommandSender) {
    let weak = app.as_weak();
    app.global::<PlayerMenuActions>()
        .on_open_playlist_url_dialog(move || {
            if let Some(app) = weak.upgrade() {
                let dialog = app.global::<PlayerDialogState>();
                if dialog.get_dialog_open() {
                    return;
                }
                dialog.set_url_dialog_draft("".into());
                dialog.set_url_dialog_error("".into());
                dialog.set_url_dialog_visible(true);
            }
        });
    let weak = app.as_weak();
    let commands = command_sender.clone();
    app.global::<PlayerDialogState>()
        .on_append_playlist_url(move |input| {
            let Some(app) = weak.upgrade() else {
                return false;
            };
            let dialog = app.global::<PlayerDialogState>();
            let result = crate::player::media_open::validate_url(input.as_str())
                .map_err(|_| dialog.get_invalid_url_message())
                .and_then(|url| {
                    crate::player::playlist_edits::submit_addition(
                        &app,
                        &commands,
                        Command::AppendFiles(vec![url.to_owned()]),
                    )
                    .map_err(Into::into)
                });
            if let Err(error) = result {
                dialog.set_url_dialog_error(error);
                return false;
            }
            true
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_binding_preferences::{Bindings, install_bindings};
    use i_slint_backend_testing::ElementHandle;
    use riina_core::key_bindings::{Settings, parse};
    use slint::{LogicalSize, SharedString, platform::WindowEvent};

    #[test]
    fn narrow_playlist_url_prompt_supports_localized_keyboard_correction_and_submission()
    -> Result<(), Box<dyn std::error::Error>> {
        use slint::platform::Key;

        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        app.set_native_video(false);
        slint::select_bundled_translation("ru")?;
        let (sender, engine) = CommandSender::recording(4);
        install_playlist_url(&app, &sender);
        app.set_loaded(true);
        app.set_reflection_known(true);
        let bindings = Rc::new(Bindings::new(parse("#@iina m toggle-mirror\n")?));
        install_bindings(
            &app,
            &Settings::default(),
            bindings,
            crate::PlaybackStore::default(),
        );
        let mirrors = Rc::new(Cell::new(0));
        let actions = mirrors.clone();
        app.global::<PlayerMenuActions>()
            .on_toggle_video_reflection(move |_| actions.set(actions.get() + 1));
        app.window().set_size(LogicalSize::new(285.0, 160.0));
        app.show()?;
        let menu = app.global::<PlayerMenuActions>();
        let dialog = app.global::<PlayerDialogState>();
        let press = |text: SharedString| {
            app.window()
                .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            app.window()
                .dispatch_event(WindowEvent::KeyReleased { text });
            slint::platform::update_timers_and_animations();
        };

        press("m".into());
        assert_eq!(mirrors.get(), 1);
        menu.invoke_open_playlist_url_dialog();
        slint::platform::update_timers_and_animations();
        assert!(dialog.get_dialog_open());
        let add = ElementHandle::find_by_accessible_label(&app, "Добавить")
            .next()
            .ok_or("Missing localized Add button")?;
        assert!(add.absolute_position().y + add.size().height <= 160.0);
        for character in "bad address".chars() {
            press(character.to_string().into());
        }
        press(Key::Return.into());
        assert_eq!(
            dialog.get_url_dialog_error(),
            "Введите действительный URL потока"
        );
        assert!(dialog.get_url_dialog_visible());
        press("m".into());
        assert_eq!(dialog.get_url_dialog_draft(), "bad addressm");
        assert!(dialog.get_url_dialog_error().is_empty());
        assert_eq!(mirrors.get(), 1);
        press(Key::Tab.into());
        press(Key::Return.into());
        assert!(!dialog.get_url_dialog_visible());
        assert!(engine.commands.try_recv().is_err());

        menu.invoke_open_playlist_url_dialog();
        slint::platform::update_timers_and_animations();
        dialog.set_url_dialog_draft("https://example.test/clip.mp4".into());
        press(Key::Tab.into());
        press(Key::Tab.into());
        press(Key::Return.into());
        assert!(!dialog.get_url_dialog_visible());
        assert_eq!(
            engine.commands.try_recv()?,
            Command::AppendFiles(vec!["https://example.test/clip.mp4".into()])
        );
        press("m".into());
        assert_eq!(mirrors.get(), 2);
        slint::select_bundled_translation("en")?;
        app.hide()?;
        Ok(())
    }
}
