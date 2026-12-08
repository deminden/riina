//! Route file manager and application selections through the current player policy.
use super::{
    ManagerState, PlayerManager, finish_after_auxiliary_close, lifecycle::OpenWork, show_and_focus,
};
use crate::{PlayerWindow, media_open, media_open::SelectionFailure, preference_load};
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

pub(crate) struct OpenGuard {
    state: Weak<RefCell<ManagerState>>,
    work: OpenWork,
}

/// The player that receives documents opened while it browses history.
struct DocumentTarget {
    app: PlayerWindow,
    display: crate::player::surface::PlayerDisplay,
    sender: riina_mpv::CommandSender,
}
impl Drop for OpenGuard {
    fn drop(&mut self) {
        let Some(owner) = self.state.upgrade() else {
            return;
        };
        let reconsider = {
            let mut owner = owner.borrow_mut();
            let deferred = owner.lifecycle.finish_open(self.work);
            // The Linux application can start with a document and no windows yet.
            let cold_open_finished = crate::platform::application_lifecycle::WINDOWLESS_COLD_OPEN
                && !owner.lifecycle.opening();
            !owner.quitting && (deferred || cold_open_finished)
        };
        if reconsider {
            let state = self.state.clone();
            // Finish after the shell callbacks and any file picker return.
            if let Err(error) = slint::spawn_local(async move {
                if let Some(state) = state.upgrade() {
                    finish_after_auxiliary_close(&state);
                }
            }) {
                crate::diagnostics::warn!("Could not reconsider closing the application: {error}");
            }
        }
    }
}

pub(super) enum ApplicationOpen {
    Desktop {
        #[cfg(target_os = "linux")]
        activation: Option<crate::platform::browser_activation::DesktopToken>,
    },
    #[cfg(target_os = "macos")]
    Panel { alternative: bool },
    #[cfg(target_os = "macos")]
    Recent,
    #[cfg(target_os = "macos")]
    Service,
}

impl ApplicationOpen {
    fn alternative(&self) -> bool {
        match self {
            #[cfg(target_os = "macos")]
            Self::Panel { alternative } => *alternative,
            _ => false,
        }
    }

    fn records_selection(&self) -> bool {
        match self {
            Self::Desktop { .. } => false,
            #[cfg(target_os = "macos")]
            Self::Service => false,
            #[cfg(target_os = "macos")]
            Self::Panel { .. } | Self::Recent => true,
        }
    }

    fn forces_current_player(&self) -> bool {
        match self {
            #[cfg(target_os = "macos")]
            Self::Service => true,
            _ => false,
        }
    }

    fn opens_new_player(&self, preferences: &riina_core::Preferences) -> bool {
        !self.forces_current_player() && preferences.allow_multiple_windows != self.alternative()
    }

    #[cfg(target_os = "linux")]
    fn take_activation(&mut self) -> Option<crate::platform::browser_activation::DesktopToken> {
        let Self::Desktop { activation } = self;
        activation.take()
    }

    fn activate(&mut self, app: &PlayerWindow) {
        #[cfg(target_os = "linux")]
        if let Some(token) = self.take_activation() {
            crate::platform::wayland_drop::activate_desktop_player(app, token);
        }
        // Unused on this target.
        #[cfg(not(target_os = "linux"))]
        let _ = app;
    }
}

impl PlayerManager {
    #[cfg(target_os = "macos")]
    pub(crate) fn open_service_media(&self, path: String) -> Result<(), &'static str> {
        let pending = self.hold_document_open().ok_or("Riina is closing")?;
        let manager = self.clone();
        slint::spawn_local(async move {
            let _pending = pending;
            manager.open_application_selection(vec![path], ApplicationOpen::Service);
        })
        .map(|_| ())
        .map_err(|_| "Riina could not schedule playback")
    }

    pub(crate) fn hold_document_open(&self) -> Option<OpenGuard> {
        self.begin_open(OpenWork::Documents)
    }

    pub(super) fn begin_open(&self, work: OpenWork) -> Option<OpenGuard> {
        let mut owner = self.state.borrow_mut();
        (!owner.quitting && owner.lifecycle.begin_open(work)).then(|| OpenGuard {
            state: Rc::downgrade(&self.state),
            work,
        })
    }

    pub(super) fn open_application_selection(
        &self,
        paths: Vec<String>,
        mut origin: ApplicationOpen,
    ) {
        if paths.is_empty()
            || self.state.borrow().quitting
            || self.open_with_existing_player(&paths, &mut origin)
        {
            return;
        }
        let manager = self.clone();
        let Some(pending) = self.hold_document_open() else {
            return;
        };
        if let Err(error) = slint::spawn_local(async move {
            let _pending = pending;
            if let Err(error) = manager.open_without_player(paths, origin).await {
                manager.report_selection_failure(error);
            }
        }) {
            crate::diagnostics::warn!("Could not schedule the selected media: {error}");
        }
    }

    fn document_target(&self) -> Option<DocumentTarget> {
        let (app, display) = self.services().history.browser_destination()?;
        let sender = self
            .state
            .borrow()
            .players
            .iter()
            .find(|player| std::ptr::eq(player.app.window(), app.window()))
            .and_then(|player| player.session.player())
            .map(riina_mpv::Player::command_sender)?;
        Some(DocumentTarget {
            app,
            display,
            sender,
        })
    }

    fn open_with_existing_player(&self, paths: &[String], origin: &mut ApplicationOpen) -> bool {
        let Some(DocumentTarget {
            app,
            display,
            sender,
        }) = self.document_target()
        else {
            return false;
        };
        if origin.records_selection() {
            crate::ui_dialogs::remember_selected_paths(&app, paths);
        }
        #[cfg(target_os = "macos")]
        if origin.forces_current_player() {
            if let Err(error) = display.reveal(&app) {
                crate::diagnostics::report(&app, error.to_string());
            } else {
                display.focus(&app);
                media_open::open_in_current_player(&app, paths.to_vec(), sender);
            }
            return true;
        }
        #[cfg(target_os = "linux")]
        if matches!(
            origin,
            ApplicationOpen::Desktop {
                activation: Some(_)
            }
        ) && app.player_preferences().get_open_in_new_player()
        {
            // The desktop token belongs to the resulting window. Let the manager
            // retain it through discovery and duplicate lookup.
            return false;
        }
        let display = media_open::SelectionDisplay::from(display);
        #[cfg(target_os = "linux")]
        let display = display.with_activation(origin.take_activation());
        media_open::file_dialog_selection(
            &app,
            paths.to_vec(),
            origin.alternative(),
            sender,
            Some(display),
        );
        true
    }

    fn report_selection_failure(&self, failure: SelectionFailure) {
        if self.state.borrow().quitting {
            return;
        }
        let dark = crate::platform::preferences_path()
            .ok()
            .and_then(|path| preference_load::read_valid(&path).ok().flatten())
            .is_none_or(|prefs| prefs.theme_material.dark_for(true));
        let alerts = self.services().open_errors;
        match failure {
            SelectionFailure::Empty => alerts.nothing_to_open(dark),
            SelectionFailure::Other(detail) => {
                crate::diagnostics::warn!("Could not open the selected media: {detail}");
                alerts.report(detail.to_string(), dark);
            }
        }
    }

    async fn open_without_player(
        &self,
        paths: Vec<String>,
        mut origin: ApplicationOpen,
    ) -> Result<(), SelectionFailure> {
        if self.state.borrow().quitting || self.open_with_existing_player(&paths, &mut origin) {
            return Ok(());
        }
        let path = crate::platform::preferences_path().map_err(|error| error.to_string())?;
        let loaded = preference_load::load(&path).map_err(|error| error.to_string())?;
        #[cfg(target_os = "macos")]
        if origin.records_selection() {
            self.services()
                .record_application_documents(&path, &loaded.preferences, &paths);
        }
        let preferences = loaded.preferences.clone();
        let new_player = origin.opens_new_player(&preferences);
        let (ready, selection) = tokio::sync::oneshot::channel();
        crate::background::spawn_named("application-media-selection", move || {
            // The requester may have stopped waiting; the reply then has no recipient.
            let _ = ready.send(media_open::prepare_application_documents(
                paths,
                &preferences,
                new_player,
            ));
        })
        .map_err(|error| error.to_string())?;
        let players = selection.await.map_err(|error| error.to_string())??;
        if self.state.borrow().quitting {
            return Ok(());
        }
        if !new_player
            && let [selection] = players.as_slice()
            && let Some(DocumentTarget {
                app,
                display,
                sender,
            }) = self.document_target()
        {
            display.reveal(&app).map_err(|error| error.to_string())?;
            display.focus(&app);
            media_open::prepared_documents(&app, selection.paths.clone(), &sender)?;
            origin.activate(&app);
            return Ok(());
        }
        for selection in players {
            if let Some(reference) = selection.duplicate_reference.as_deref()
                && let Some(player) = self.existing_player(reference, &loaded.preferences)
            {
                show_and_focus(&player, &player);
                origin.activate(&player);
                continue;
            }
            let media = crate::player_ui::InitialMedia {
                files: selection
                    .paths
                    .into_iter()
                    .map(std::ffi::OsString::from)
                    .collect(),
                ..Default::default()
            };
            let _id = self
                .open_new_player::<PlayerWindow>(None, media, loaded.clone())
                .map_err(String::from)?;
            #[cfg(target_os = "linux")]
            if let Some(token) = origin.take_activation()
                && let Some(player) = self
                    .state
                    .borrow()
                    .players
                    .iter()
                    .find(|player| player.id == _id)
            {
                crate::platform::wayland_drop::activate_desktop_player(&player.app, token);
            }
        }
        Ok(())
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::ApplicationOpen;
    use riina_core::Preferences;

    #[test]
    fn service_selection_reuses_the_player_independently_of_file_menu_preferences() {
        for allow_multiple_windows in [false, true] {
            let preferences = Preferences {
                allow_multiple_windows,
                ..Preferences::default()
            };
            assert!(!ApplicationOpen::Service.opens_new_player(&preferences));
            assert!(!ApplicationOpen::Service.records_selection());
            assert_eq!(
                ApplicationOpen::Panel { alternative: true }.opens_new_player(&preferences),
                !allow_multiple_windows,
            );
        }
    }
}
