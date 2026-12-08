//! Keep the decoder choice and pending filter edit attached to one player.
use super::{ObserverId, context::PlayerContext, profile_playback::ProfilePlayback};
use crate::PlayerWindow;
use crate::auxiliary_windows::WindowError;
use riina_core::{Command, Playback, sync::lock, video_controls::HardwareDecoder};
use riina_ui::{VideoFilterDecoderChoice, VideoFilterDecoderWindow};
use slint::{CloseRequestResponse, ComponentHandle, winit_030::WinitWindowAccessor};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

type Apply = Box<dyn FnOnce(&PlayerWindow, bool) -> Result<(), WindowError>>;

pub(crate) fn send(
    app: &PlayerWindow,
    sender: &riina_mpv::CommandSender,
    command: Command,
) -> Result<(), WindowError> {
    let sender = sender.clone();
    let generation = for_window(app).map(|owner| lock(owner.context.playback()).generation);
    submit(app, command, move |_, command| {
        if let Some(command) = command {
            if let Some(generation) = generation {
                sender.send_for_media(generation, command)?;
            } else {
                sender.send(command)?;
            }
        }
        Ok(())
    })
}

fn for_window(app: &PlayerWindow) -> Option<Rc<Compatibility>> {
    ObserverId::for_window(app).and_then(ObserverId::video_filter_compatibility)
}

pub(super) struct Compatibility {
    context: PlayerContext,
    profile: Weak<ProfilePlayback>,
    pending: RefCell<Option<Warning>>,
}

struct Warning {
    window: VideoFilterDecoderWindow,
    media: Media,
    apply: Apply,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Media {
    generation: u64,
    request: i32,
}

impl Media {
    fn current(app: &PlayerWindow, state: &Playback) -> Self {
        Self {
            generation: state.generation,
            request: app.get_media_request_generation(),
        }
    }
}

pub(crate) fn submit(
    app: &PlayerWindow,
    command: Command,
    apply: impl FnOnce(&PlayerWindow, Option<Command>) -> Result<(), WindowError> + 'static,
) -> Result<(), WindowError> {
    let Some(compatibility) = for_window(app) else {
        return apply(app, Some(command));
    };
    if compatibility.pending.borrow().is_some() {
        return Err("Answer the hardware decoding prompt before editing another filter".into());
    }
    let media = {
        let state = lock(compatibility.context.playback());
        requires_choice(&command, &state).then(|| Media::current(app, &state))
    };
    match media {
        Some(media) => compatibility.prompt(
            app,
            media,
            Box::new(move |app, accepted| apply(app, accepted.then_some(command))),
        ),
        None => apply(app, Some(command)),
    }
}

impl Compatibility {
    pub(super) fn new(context: &PlayerContext, profile: Weak<ProfilePlayback>) -> Self {
        Self {
            context: context.clone(),
            profile,
            pending: RefCell::default(),
        }
    }

    fn prompt(
        self: &Rc<Self>,
        app: &PlayerWindow,
        media: Media,
        apply: Apply,
    ) -> Result<(), WindowError> {
        let dialogs = app.dialog_state();
        if dialogs.get_dialog_open() {
            return Err("Close the current dialog before changing video filters".into());
        }
        let window = VideoFilterDecoderWindow::new()?;
        crate::appearance_preferences::install_system_typography(&window);
        window.set_dark_theme(app.appearance().get_dark_theme());
        crate::platform::center_auxiliary_window(&window, app);
        let weak = Rc::downgrade(self);
        window.on_answered(move |choice| {
            if let Some(owner) = weak.upgrade() {
                owner.answer(choice);
            }
        });
        let weak = Rc::downgrade(self);
        window.window().on_close_requested(move || {
            if let Some(owner) = weak.upgrade() {
                owner.answer(VideoFilterDecoderChoice::Cancel);
            }
            CloseRequestResponse::HideWindow
        });
        crate::platform::show_window(&window)?;
        window.invoke_focus_default();
        window
            .window()
            .with_winit_window(|window| window.focus_window());
        self.pending.replace(Some(Warning {
            window,
            media,
            apply,
        }));
        dialogs.set_dialog_open(true);
        Ok(())
    }

    fn answer(&self, choice: VideoFilterDecoderChoice) {
        let Some(Warning {
            window,
            media,
            apply,
        }) = self.pending.take()
        else {
            return;
        };
        let Some(app) = self.context.app() else {
            // A window that is already closing has nothing left to hide.
            let _ = window.hide();
            return;
        };
        let (current, auto) = {
            let state = lock(self.context.playback());
            (
                Media::current(&app, &state) == media,
                state.hardware_decoding.as_deref() == Some("auto"),
            )
        };
        if current {
            let decision = match choice {
                VideoFilterDecoderChoice::Cancel => None,
                VideoFilterDecoderChoice::Software => Some(HardwareDecoder::Disabled),
                VideoFilterDecoderChoice::Copy => Some(HardwareDecoder::AutoCopy),
            };
            let result = if let Some(mode) = decision.filter(|_| auto) {
                self.change_decoder(&app, media.generation, mode)
            } else {
                Ok(())
            };
            if let Err(error) = result.and_then(|()| apply(&app, decision.is_some())) {
                crate::diagnostics::report(&app, error);
            }
        }
        // A window that is already closing has nothing left to hide.
        let _ = window.hide();
        app.dialog_state().set_dialog_open(false);
    }

    fn change_decoder(
        &self,
        app: &PlayerWindow,
        generation: u64,
        mode: HardwareDecoder,
    ) -> Result<(), WindowError> {
        self.context
            .commands()
            .send_for_media(generation, Command::HardwareDecoding(mode))?;
        let model = self.context.preferences();
        let path = self.context.preferences_path();
        if let Err(error) = crate::preference_store::update(path, &model.snapshot(), |saved| {
            saved.hardware_decoder = mode;
            Ok(())
        }) {
            crate::diagnostics::report(app, format!("Could not save hardware decoding: {error}"));
        } else {
            model.adopt_committed(|saved| saved.hardware_decoder = mode);
            app.player_preferences()
                .set_hardware_decoder_index(crate::codec_preferences::index(mode));
            if let Some(profile) = self.profile.upgrade() {
                profile.publish_hardware_decoder(path, app, mode);
            }
        }
        Ok(())
    }
}

impl Drop for Compatibility {
    fn drop(&mut self) {
        if let Some(warning) = self.pending.get_mut().take() {
            // A window that is already closing has nothing left to hide.
            let _ = warning.window.hide();
        }
    }
}

fn requires_choice(command: &Command, state: &Playback) -> bool {
    if state.hardware_decoding.as_deref() != Some("auto") {
        return false;
    }
    match command {
        Command::ToggleVideoReflection(axis) => axis.observed(state.video_filters.as_deref()) == Some(false),
        Command::SetVideoFilterAt { .. } => command.plan(state).is_ok(),
        Command::AddVideoFilter(_)
        | Command::ToggleVideoFilter(_)
        | Command::VideoCrop(Some(_))
        | Command::ExitCrop { rectangle: Some(_), .. } => command.plan(state).is_ok_and(|plan| {
            plan.commands.iter().any(|args| {
                matches!(args.as_slice(), [chain, operation, ..] if chain == "vf" && operation == "add")
            })
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
