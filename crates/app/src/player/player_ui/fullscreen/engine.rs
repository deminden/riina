//! Reconcile engine fullscreen observations with confirmed desktop writes.

use crate::PlayerWindow;
use riina_core::{Command, Playback};
use riina_mpv::CommandSender;
use std::cell::{Cell, RefCell};

#[derive(Default)]
pub(super) struct FullscreenFlag {
    commands: RefCell<Option<CommandSender>>,
    revision: Cell<u64>,
}

impl FullscreenFlag {
    pub(super) fn bind(&self, commands: CommandSender) {
        self.commands.replace(Some(commands));
    }

    pub(super) fn requested(
        &self,
        current: &Playback,
        previous: Option<&Playback>,
    ) -> Option<bool> {
        let revision = self.revision.get();
        // A flag from an earlier desktop write can arrive after the next
        // window transition. Wait for the worker's read of the latest write.
        if !current.phase.has_loaded_file() || current.fullscreen_write_settled < revision {
            return None;
        }
        let enabled = current.window_fullscreen?;
        previous
            .is_none_or(|old| {
                !old.phase.has_loaded_file()
                    || old.window_fullscreen != Some(enabled)
                    || old.fullscreen_write_settled < revision
            })
            .then_some(enabled)
    }

    pub(super) fn write(&self, app: &PlayerWindow, enabled: bool) {
        let commands = self.commands.borrow();
        let Some(commands) = commands.as_ref() else {
            return;
        };
        let revision = self.revision.get() + 1;
        match commands.send(Command::SetWindowFullscreen { enabled, revision }) {
            Ok(()) => self.revision.set(revision),
            Err(error) => crate::diagnostics::report(app, error),
        }
    }
}
