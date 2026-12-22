//! Route control and native window callbacks back to the owning application.
use super::{Application, NativePlayer};
use crate::plugins::plugin_players::Ticket;
use crate::{PlayerWindow, platform::application_lifecycle::ClosedWindow, player_ui::InitialMedia};
use slint::{CloseRequestResponse, ComponentHandle};
use std::{rc::Weak, sync::Arc};

#[derive(Clone)]
pub(super) enum Origin {
    Player(slint::Weak<PlayerWindow>),
    Welcome(slint::Weak<PlayerWindow>),
    History(slint::Weak<crate::PlaybackHistoryWindow>),
    CommandLine,
    BrowserLink,
    Documents,
    ReturnToWelcome,
}

#[derive(Clone)]
pub(in super::super) struct WindowActions {
    pub(super) application: Weak<Application>,
    pub(super) player: Weak<NativePlayer>,
    pub(super) origin: Option<Origin>,
    pub(super) managed: Option<Arc<Ticket>>,
}

impl WindowActions {
    pub(in super::super) fn playback_stopped(&self, request: u32) {
        let application = self.application.clone();
        let player = self.player.clone();
        schedule(move || {
            if let (Some(application), Some(player)) = (application.upgrade(), player.upgrade()) {
                application.finish_stop(&player, request);
            }
        });
    }

    pub(in super::super) fn is_initial_window(&self) -> bool {
        self.origin.is_none()
    }

    pub(in super::super) fn opens_welcome(&self) -> bool {
        matches!(
            self.origin,
            Some(Origin::Welcome(_) | Origin::ReturnToWelcome)
        )
    }

    pub(in super::super) fn bind_welcome_close(
        &self,
        app: &PlayerWindow,
        welcome: &crate::WelcomeWindow,
    ) {
        let actions = self.clone();
        let owner = app.as_weak();
        welcome.window().on_close_requested(move || {
            if !owner
                .upgrade()
                .is_some_and(|app| app.dialog_state().get_dialog_open())
            {
                actions.close_welcome();
            }
            CloseRequestResponse::KeepWindowShown
        });
    }

    pub(in super::super) fn bind(&self, app: &PlayerWindow) {
        let actions = self.clone();
        let controls = app.as_weak();
        app.window().on_close_requested(move || {
            if !controls
                .upgrade()
                .is_some_and(|app| app.dialog_state().get_dialog_open())
            {
                actions.close();
            }
            CloseRequestResponse::KeepWindowShown
        });

        let menus = app.menu_actions();
        let actions = self.clone();
        menus.on_close_player(move || actions.close());
        let application = self.application.clone();
        let welcome_owner = app.as_weak();
        menus.on_create_welcome_window(move || {
            let (application, owner) = (application.clone(), welcome_owner.clone());
            schedule(move || {
                if let (Some(application), Some(owner)) = (application.upgrade(), owner.upgrade())
                    && owner.get_player_manager_ready()
                    && let Err(error) = application.open_welcome(&owner)
                {
                    crate::diagnostics::report(&owner, error.to_string());
                }
            });
        });
        let application = self.application.clone();
        menus.on_quit_riina(move || {
            let application = application.clone();
            schedule(move || {
                if let Some(application) = application.upgrade() {
                    application.quit();
                }
            });
        });

        let owner = app.as_weak();
        let application = self.application.clone();
        let player = self.player.clone();
        app.on_open_player_requested(move |paths, reference, position, explicit_playlist| {
            let owner = owner.clone();
            let application = application.clone();
            let player = player.clone();
            schedule(move || {
                if let (Some(application), Some(owner), Some(player)) =
                    (application.upgrade(), owner.upgrade(), player.upgrade())
                    && owner.get_player_manager_ready()
                    && !application.quitting.get()
                    && application.owns(&player)
                {
                    let media =
                        InitialMedia::for_window_selection(&paths, position, explicit_playlist);
                    if let Err(error) = application.open(&owner, media, reference.as_str()) {
                        crate::diagnostics::report(&owner, error.to_string());
                    }
                }
            });
        });
        app.set_player_manager_ready(true);
    }

    pub(in super::super) fn close(&self) {
        self.close_for(ClosedWindow::Player);
    }

    pub(in super::super) fn close_welcome(&self) {
        self.close_for(ClosedWindow::Welcome);
    }

    fn close_for(&self, closed: ClosedWindow) {
        if let Some(player) = self.player.upgrade()
            && let Some(app) = player.chrome.borrow().as_ref()
        {
            app.set_player_manager_ready(false);
        }
        let application = self.application.clone();
        let player = self.player.clone();
        let managed = self.managed.clone();
        schedule(move || {
            if let Some(ticket) = managed {
                ticket.close();
            }
            if let (Some(application), Some(player)) = (application.upgrade(), player.upgrade()) {
                application.close(&player, closed);
            }
        });
    }

    pub(in super::super) fn startup_failed(&self, error: Box<dyn std::error::Error>) {
        if let Some(ticket) = &self.managed {
            ticket.close();
        }
        let (Some(application), Some(player)) = (self.application.upgrade(), self.player.upgrade())
        else {
            return;
        };
        match &self.origin {
            Some(Origin::Player(origin) | Origin::Welcome(origin)) => {
                if let Some(app) = origin.upgrade() {
                    crate::diagnostics::report(&app, error.to_string());
                } else {
                    crate::diagnostics::warn!("Could not open the new player: {error}");
                }
            }
            Some(Origin::History(origin)) => {
                if let Some(window) = origin.upgrade() {
                    crate::playback_history_window::report(&window, error.to_string());
                } else {
                    crate::diagnostics::warn!(
                        "Could not open media from Playback History: {error}"
                    );
                }
            }
            Some(Origin::BrowserLink) => {
                crate::diagnostics::warn!("Could not initialize the browser-link player: {error}");
            }
            Some(Origin::Documents) => application.report_document_error(error.to_string()),
            Some(Origin::ReturnToWelcome) => {
                crate::diagnostics::warn!("Could not reopen the welcome window: {error}");
            }
            None | Some(Origin::CommandLine) => {
                *application.initial_error.borrow_mut() = Some(error);
                application.quit();
                return;
            }
        }
        application.close(&player, ClosedWindow::Retired);
    }
}

fn schedule(action: impl FnOnce() + 'static) {
    if let Err(error) = slint::spawn_local(async move { action() }) {
        crate::diagnostics::warn!("Could not route the native player action: {error}");
    }
}
