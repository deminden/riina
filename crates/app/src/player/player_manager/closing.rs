//! Retire player resources and apply the application policy when the last window closes.
use super::{
    ManagedPlayer, ManagerState, PlayerManager,
    lifecycle::{EmptyAction, Remaining},
};
use crate::{
    PlayerWindow, WelcomeWindow,
    platform::application_lifecycle::{self, ClosedWindow, LastWindowAction},
    player::surface::PlayerDisplay,
    player_ui::InitialMedia,
};
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

#[derive(Clone, Copy)]
pub(super) enum PlayerClose {
    Player { was_visible: bool },
    Welcome,
    FailedWelcome,
}

impl ManagedPlayer {
    fn hide_windows(&self) {
        crate::platform::player_screen::remember(&self.app, self.app.window());
        self.app.set_player_manager_ready(false);
        self.app.invoke_window_will_close();
        self.app
            .sidebar_actions()
            .invoke_dismiss_native_subtitle_color();
        self.session.prepare_to_close();
        if let Some(welcome) = &self.welcome {
            // Keep releasing the session if a window is already closing.
            let _ = welcome.hide();
        }
        if self.app.window().is_visible() {
            self.app.invoke_dismiss_font_picker();
            // Slint holds a strong reference while the player is visible.
            // Release its borrowed texture before unmapping its GL surface.
            self.app
                .rendered_video()
                .set_video_frame(slint::Image::default());
            self.app.set_engine_ready(false);
            if let Err(error) = self.app.hide() {
                crate::diagnostics::warn!("Could not hide the closing player window: {error}");
            }
        }
    }
}

pub(super) fn schedule_close(state: Weak<RefCell<ManagerState>>, id: u64, source: PlayerClose) {
    // Discovery may return before the event loop runs deferred teardown.
    if let Some(owner) = state.upgrade() {
        let app = owner
            .borrow()
            .players
            .iter()
            .find(|player| player.id == id)
            .map(|player| player.app.clone_strong());
        if let Some(app) = app {
            app.set_player_manager_ready(false);
        }
    }
    let scheduled = slint::spawn_local(async move {
        if let Some(state) = state.upgrade() {
            close_player(&state, id, source);
        }
    });
    if let Err(error) = scheduled {
        crate::diagnostics::warn!("Could not schedule player close: {error}");
    }
}

pub(super) fn schedule_welcome(
    state: Weak<RefCell<ManagerState>>,
    owner: Option<slint::Weak<PlayerWindow>>,
) {
    if let Err(error) = slint::spawn_local(async move {
        let Some(state) = state.upgrade() else { return };
        let window = owner.as_ref().and_then(slint::Weak::upgrade);
        if owner.is_some()
            && window
                .as_ref()
                .is_none_or(|app| !app.get_player_manager_ready())
        {
            return;
        }
        if let Err(error) = show_welcome(&state, window.as_ref()) {
            crate::diagnostics::warn!("Could not open a new Welcome window: {error}");
        }
    }) {
        crate::diagnostics::warn!("Could not schedule a new Welcome window: {error}");
    }
}

pub(super) fn schedule_quit(state: Weak<RefCell<ManagerState>>) {
    let Some(owner) = state.upgrade() else { return };
    {
        let mut owner = owner.borrow_mut();
        if std::mem::replace(&mut owner.quitting, true) {
            return;
        }
    }
    let scheduled = slint::spawn_local(async move {
        let Some(state) = state.upgrade() else { return };
        let services = state.borrow().services.clone();
        application_lifecycle::hide_auxiliary_tools(&services);
        let players = std::mem::take(&mut state.borrow_mut().players);
        for player in players {
            if let Err(error) = player.session.save(&player.app) {
                crate::diagnostics::warn!("Could not save player state before quitting: {error}");
            }
            player.hide_windows();
        }
        // Shutdown may already have ended the event loop.
        let _ = slint::quit_event_loop();
    });
    if let Err(error) = scheduled {
        owner.borrow_mut().quitting = false;
        crate::diagnostics::warn!("Could not schedule application quit: {error}");
    }
}

pub(super) fn close_player(state: &Rc<RefCell<ManagerState>>, id: u64, source: PlayerClose) {
    let removed = {
        let mut state = state.borrow_mut();
        state
            .players
            .iter()
            .position(|player| player.id == id)
            .map(|index| state.players.remove(index))
    };
    let Some(player) = removed else { return };
    // Slint may hide the window before the deferred close runs.
    let player_was_visible = matches!(
        source,
        PlayerClose::Welcome | PlayerClose::Player { was_visible: true }
    ) || player.app.window().is_visible()
        || player
            .welcome
            .as_ref()
            .is_some_and(|welcome| welcome.window().is_visible());
    if let Err(error) = player.session.save(&player.app) {
        crate::diagnostics::report(&player.app, error.to_string());
    }
    player.hide_windows();
    let quit = player
        .app
        .player_preferences()
        .get_quit_when_no_opened_window();
    drop(player);
    let closed = match source {
        PlayerClose::Player { .. } => ClosedWindow::Player,
        PlayerClose::Welcome => ClosedWindow::Welcome,
        PlayerClose::FailedWelcome => ClosedWindow::Retired,
    };
    after_player_disappeared(
        state,
        Disappearance {
            closed,
            player_was_visible,
            quit_when_empty: quit,
        },
    );
}

pub(super) fn finish_stop(state: &Rc<RefCell<ManagerState>>, id: u64, request: u32) {
    let (player, retain, services) = {
        let state = state.borrow();
        if state.quitting {
            return;
        }
        let Some(player) = state.players.iter().find(|player| player.id == id) else {
            return;
        };
        let retain = application_lifecycle::HAS_IDLE_MENU
            || state
                .players
                .iter()
                .any(|other| other.id != id && !other.session.is_parked());
        (player.clone(), retain, state.services.clone())
    };
    let Some(disposition) = player.session.completed_stop(&player.app, request) else {
        return;
    };
    let display = PlayerDisplay {
        welcome: player.welcome.as_ref().map(ComponentHandle::as_weak),
        host: None,
    };
    if application_lifecycle::apply_stop_disposition(&services, &player.app, disposition)
        && retain
        && player.session.park_after_stop(&player.app, &display)
    {
        let quit = player
            .app
            .player_preferences()
            .get_quit_when_no_opened_window();
        after_player_disappeared(
            state,
            Disappearance {
                closed: ClosedWindow::Player,
                player_was_visible: true,
                quit_when_empty: quit,
            },
        );
    } else {
        drop(player);
        close_player(state, id, PlayerClose::Player { was_visible: true });
    }
}

/// How the last player left and what the application should do afterwards.
struct Disappearance {
    closed: ClosedWindow,
    player_was_visible: bool,
    quit_when_empty: bool,
}

fn after_player_disappeared(state: &Rc<RefCell<ManagerState>>, disappearance: Disappearance) {
    let Disappearance {
        closed,
        player_was_visible,
        quit_when_empty,
    } = disappearance;
    let (services, retired) = {
        let mut state = state.borrow_mut();
        if state.has_open_players() {
            return;
        }
        let retired = if application_lifecycle::HAS_IDLE_MENU {
            Vec::new()
        } else {
            std::mem::take(&mut state.players)
        };
        (state.services.clone(), retired)
    };
    for player in retired {
        player.hide_windows();
    }
    application_lifecycle::after_last_player_closed(&services);
    let tools_visible = application_lifecycle::auxiliary_is_visible(&services);
    let action = state.borrow_mut().lifecycle.after_last_player_close(
        Remaining {
            tools_visible,
            has_idle_menu: application_lifecycle::HAS_IDLE_MENU,
        },
        closed,
        player_was_visible,
    );
    match action {
        EmptyAction::Wait | EmptyAction::IdleMenu => application_lifecycle::show_idle_menu(),
        EmptyAction::FinishClose(closed) => {
            finish_empty_application(state, quit_when_empty, closed)
        }
    }
}

pub(super) fn finish_after_auxiliary_close(state: &Rc<RefCell<ManagerState>>) {
    let action = {
        let mut state = state.borrow_mut();
        if state.quitting || state.has_open_players() {
            return;
        }
        let tools_visible = application_lifecycle::auxiliary_is_visible(&state.services);
        state.lifecycle.after_barrier(Remaining {
            tools_visible,
            has_idle_menu: application_lifecycle::HAS_IDLE_MENU,
        })
    };
    match action {
        EmptyAction::Wait => {}
        EmptyAction::IdleMenu => application_lifecycle::show_idle_menu(),
        EmptyAction::FinishClose(closed) => finish_after_last_player(state, closed),
    }
}

fn finish_after_last_player(state: &Rc<RefCell<ManagerState>>, closed: ClosedWindow) {
    let quit = crate::platform::preferences_path()
        .ok()
        .and_then(|path| crate::preference_load::load(&path).ok())
        .is_none_or(|loaded| loaded.preferences.quit_when_no_opened_window);
    finish_empty_application(state, quit, closed);
}

fn finish_empty_application(state: &Rc<RefCell<ManagerState>>, quit: bool, closed: ClosedWindow) {
    match application_lifecycle::last_window_action(
        quit,
        closed,
        application_lifecycle::IdleMenu::NATIVE,
    ) {
        LastWindowAction::IdleMenu => application_lifecycle::show_idle_menu(),
        LastWindowAction::Welcome => {
            if let Err(error) = show_welcome(state, None) {
                crate::diagnostics::warn!("Could not reopen the welcome window: {error}");
                quit_empty_application(state);
            }
        }
        LastWindowAction::Quit => quit_empty_application(state),
    }
}

fn quit_empty_application(state: &Rc<RefCell<ManagerState>>) {
    let services = {
        let mut state = state.borrow_mut();
        state.quitting = true;
        state.services.clone()
    };
    application_lifecycle::hide_auxiliary_tools(&services);
    // Fails only when the event loop is not running, so there is nothing to quit.
    let _ = slint::quit_event_loop();
}

pub(super) fn show_welcome(
    state: &Rc<RefCell<ManagerState>>,
    owner: Option<&PlayerWindow>,
) -> Result<(), Box<dyn std::error::Error>> {
    if state.borrow().quitting {
        return Ok(());
    }
    let app = crate::platform::startup::new_shared_player()?;
    let welcome = WelcomeWindow::new()?;
    crate::appearance_preferences::install_system_typography(&welcome);
    let loaded = crate::preference_load::load(&crate::platform::preferences_path()?)?;
    let media_geometry = crate::window_aspect::MediaGeometry::default();
    let services = state.borrow().services.clone();
    let session = crate::player_ui::configure_player(
        &app,
        None,
        InitialMedia::default(),
        Some(&welcome),
        loaded,
        media_geometry,
        services,
    )?;
    let manager = PlayerManager {
        state: state.clone(),
    };
    let id = manager.attach(&app, Some(welcome.clone_strong()), session);
    if let Err(error) =
        crate::auxiliary_windows::frame_autosave::show_welcome(&welcome, owner.unwrap_or(&app))
    {
        close_player(state, id, PlayerClose::FailedWelcome);
        return Err(error.into());
    }
    crate::platform::apply_window_material(&welcome, crate::platform::SurfaceRole::Welcome);
    manager
        .services()
        .present_release_highlights(&app, Some(&welcome));
    Ok(())
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::super::lifecycle::OpenWork;
    use super::*;

    #[test]
    fn a_close_that_arrives_while_a_player_opens_waits_without_holding_the_state() {
        let state = Rc::new(RefCell::new(ManagerState::default()));
        assert!(state.borrow_mut().lifecycle.begin_open(OpenWork::Documents));
        after_player_disappeared(
            &state,
            Disappearance {
                closed: ClosedWindow::Player,
                player_was_visible: true,
                quit_when_empty: true,
            },
        );
        let mut current = state
            .try_borrow_mut()
            .expect("no borrow outlives the close");
        assert!(!current.quitting);
        assert!(current.lifecycle.finish_open(OpenWork::Documents));
    }

    #[test]
    fn closing_a_player_the_manager_no_longer_owns_changes_nothing() {
        let state = Rc::new(RefCell::new(ManagerState::default()));
        assert!(state.borrow_mut().lifecycle.begin_open(OpenWork::Documents));
        close_player(&state, 7, PlayerClose::Player { was_visible: true });
        let mut current = state
            .try_borrow_mut()
            .expect("no borrow outlives the close");
        assert!(current.players.is_empty());
        assert!(!current.lifecycle.finish_open(OpenWork::Documents));
    }
}
