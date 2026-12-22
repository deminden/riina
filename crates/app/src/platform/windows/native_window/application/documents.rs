//! Files that Explorer, the Jump List or a second launch hands to this application.
use super::{Application, NativeLaunch, Origin};
use crate::{
    media_open::{self, SelectionDisplay, SelectionFailure},
    platform::application_lifecycle::{ClosedWindow, IdleMenu, last_window_action},
    player_ui::InitialMedia,
    preference_load,
    startup_arguments::StartupArguments,
};
use riina_core::Preferences;
use slint::{ComponentHandle, Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    ffi::OsString,
    rc::Rc,
    time::Duration,
};

// Explorer starts one process for each selected file. Those processes arrive
// within a few tens of milliseconds of each other.
const SELECTION_GAP: Duration = Duration::from_millis(250);
const PLAYER_START_RETRY: Duration = Duration::from_millis(50);

#[derive(Default)]
pub(super) struct Pending {
    paths: RefCell<Vec<String>>,
    timer: Timer,
    preparing: Cell<usize>,
}

/// Separate windows can open as each file arrives. A shared destination needs
/// the whole selection first, or later files would replace earlier ones.
fn shares_a_player(preferences: &Preferences) -> bool {
    preferences.group_simultaneous_opens_in_playlist || !preferences.allow_multiple_windows
}

/// Apply the saved window policy to a selection that also starts the application.
pub(crate) fn gather_selection(
    arguments: &mut StartupArguments,
    preferences: &Preferences,
    inbox: &crate::browser_links::Inbox,
) {
    if shares_a_player(preferences) {
        arguments.add_documents(inbox.gather_documents(SELECTION_GAP));
    } else {
        arguments.separate_documents();
    }
}

impl Application {
    pub(super) fn receive_documents(self: &Rc<Self>, paths: Vec<String>) {
        if self.quitting.get() {
            return;
        }
        if paths.is_empty() {
            self.reopen();
            return;
        }
        self.documents.paths.borrow_mut().extend(paths);
        let wait = match current_preferences() {
            Ok(preferences) if !shares_a_player(&preferences) => Duration::ZERO,
            _ => SELECTION_GAP,
        };
        self.schedule_documents(wait);
    }

    fn schedule_documents(self: &Rc<Self>, wait: Duration) {
        let application = Rc::downgrade(self);
        self.documents
            .timer
            .start(TimerMode::SingleShot, wait, move || {
                if let Some(application) = application.upgrade() {
                    application.open_documents();
                }
            });
    }

    fn open_documents(self: &Rc<Self>) {
        if self.quitting.get() {
            return;
        }
        let preferences = match current_preferences() {
            Ok(preferences) => preferences,
            Err(error) => {
                self.documents.paths.borrow_mut().clear();
                self.report_document_error(error);
                return;
            }
        };
        if !preferences.allow_multiple_windows {
            // The only player may still be creating its windows and engine.
            let starting = self
                .players
                .borrow()
                .iter()
                .any(|player| player.session.borrow().is_none());
            if starting {
                self.schedule_documents(PLAYER_START_RETRY);
                return;
            }
            if self.open_in_active_player() {
                return;
            }
        }
        let paths = std::mem::take(&mut *self.documents.paths.borrow_mut());
        if paths.is_empty() {
            return;
        }
        self.documents
            .preparing
            .set(self.documents.preparing.get() + 1);
        let application = self.clone();
        if let Err(error) = slint::spawn_local(async move {
            let result = application.open_in_new_players(paths, preferences).await;
            application.finish_documents(result);
        }) {
            self.finish_documents(Err(error.to_string().into()));
        }
    }

    fn finish_documents(self: &Rc<Self>, result: Result<(), SelectionFailure>) {
        self.documents
            .preparing
            .set(self.documents.preparing.get().saturating_sub(1));
        match result {
            Ok(()) => {}
            Err(SelectionFailure::Empty) if !self.quitting.get() => {
                self.services.open_errors.nothing_to_open(prefers_dark());
            }
            Err(SelectionFailure::Empty) => {}
            Err(SelectionFailure::Other(error)) => self.report_document_error(error.to_string()),
        }
        self.finish_when_empty();
    }

    /// Whether an accepted selection is still being read, which keeps an
    /// application without windows open until its player appears.
    pub(super) fn documents_pending(&self) -> bool {
        self.documents.preparing.get() != 0 || !self.documents.paths.borrow().is_empty()
    }

    fn open_in_active_player(&self) -> bool {
        let Some((app, display)) = self.services.history.browser_destination() else {
            return false;
        };
        let sender = self
            .players
            .borrow()
            .iter()
            .find(|player| player.owns_controls(&app))
            .and_then(|player| {
                let session = player.session.borrow();
                Some(session.as_ref()?.player()?.command_sender())
            });
        let Some(sender) = sender else {
            return false;
        };
        let paths = std::mem::take(&mut *self.documents.paths.borrow_mut());
        media_open::file_dialog_selection(
            &app,
            paths,
            false,
            sender,
            Some(SelectionDisplay::from(display)),
        );
        true
    }

    async fn open_in_new_players(
        self: &Rc<Self>,
        paths: Vec<String>,
        preferences: Preferences,
    ) -> Result<(), SelectionFailure> {
        let (ready, selection) = tokio::sync::oneshot::channel();
        crate::background::spawn_named("application-media-selection", move || {
            let new_player = preferences.allow_multiple_windows;
            // The requester may have stopped waiting; the reply then has no recipient.
            let _ = ready.send(media_open::prepare_application_documents(
                paths,
                &preferences,
                new_player,
            ));
        })
        .map_err(|error| error.to_string())?;
        for selection in selection.await.map_err(|error| error.to_string())?? {
            if self.quitting.get() {
                return Ok(());
            }
            self.open_selection(selection)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub(super) fn open_selection(
        self: &Rc<Self>,
        selection: media_open::PlayerSelection,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let loaded = preference_load::load(&crate::platform::preferences_path()?)?;
        if let Some(reference) = selection.duplicate_reference.as_deref()
            && let Some(player) = self.player_with(reference, &loaded.preferences)
        {
            player.bring_forward();
            return Ok(());
        }
        let owner_center = self
            .services
            .history
            .browser_destination()
            .and_then(|(app, _)| crate::platform::player_window_center(app.window()));
        let player = self.launch(
            NativeLaunch {
                media: InitialMedia {
                    files: selection.paths.into_iter().map(OsString::from).collect(),
                    explicit_playlist: selection.explicit_playlist,
                    ..Default::default()
                },
                owner_center,
                loaded,
            },
            Some(Origin::Documents),
        )?;
        player.bring_forward();
        Ok(())
    }

    /// A second launch without files brings the last player forward, as
    /// activating a running application does on macOS.
    fn reopen(self: &Rc<Self>) {
        if let Some((app, display)) = self.services.history.browser_destination() {
            if let Some(window) = display.switchable(&app) {
                window.focus();
            }
        } else if !self.has_open_players()
            && let Err(error) = self.return_to_welcome()
        {
            crate::diagnostics::warn!("Could not reopen the welcome window: {error}");
        }
    }

    pub(super) fn report_document_error(&self, detail: String) {
        crate::diagnostics::warn!("Could not open the selected media: {detail}");
        if !self.quitting.get() {
            self.services.open_errors.report(detail, prefers_dark());
            // Keep the application open for the alert if this was its only work.
            if !self.has_open_players() {
                self.pending_close.set(Some(last_window_action(
                    true,
                    ClosedWindow::Retired,
                    IdleMenu::Unavailable,
                )));
            }
        }
    }
}

fn current_preferences() -> Result<Preferences, String> {
    let path = crate::platform::preferences_path().map_err(|error| error.to_string())?;
    preference_load::load(&path)
        .map(|loaded| loaded.preferences)
        .map_err(|error| error.to_string())
}

fn prefers_dark() -> bool {
    current_preferences()
        .ok()
        .is_none_or(|preferences| preferences.theme_material.dark_for(true))
}
