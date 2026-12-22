//! Own independent shared-renderer player windows for the application lifetime.
mod closing;
pub(crate) mod document_open;
mod error;
#[cfg(target_os = "macos")]
pub(crate) mod launch;
mod lifecycle;

use self::{
    closing::{
        PlayerClose, close_player, finish_after_auxiliary_close, finish_stop, schedule_close,
        schedule_quit, schedule_welcome,
    },
    lifecycle::WindowLifecycle,
};
use crate::{
    PlayerWindow, WelcomeWindow,
    platform::application_lifecycle,
    player_ui::{ApplicationServices, InitialMedia, UiSession},
    preference_load::LoadedPreferences,
};
pub(crate) use error::PlayerOpenError;
use slint::{CloseRequestResponse, ComponentHandle, winit_030::WinitWindowAccessor};
use std::{cell::RefCell, rc::Rc};

struct ManagedPlayer {
    id: u64,
    session: UiSession,
    welcome: Option<WelcomeWindow>,
    app: PlayerWindow,
}

#[derive(Default)]
struct ManagerState {
    next_id: u64,
    players: Vec<Rc<ManagedPlayer>>,
    services: ApplicationServices,
    quitting: bool,
    lifecycle: WindowLifecycle,
}

impl ManagerState {
    fn has_open_players(&self) -> bool {
        self.players
            .iter()
            .any(|player| !player.session.is_parked())
    }
}

/// Owns every player window for the application lifetime.
///
/// Re-entrancy rule: a `ManagerState` borrow lasts only for the statement that
/// reads or changes the state. None is held across a Slint callback, a window
/// show or hide, or a platform call, because each of these can re-enter the
/// manager (a close request can arrive while a player is still opening).
#[derive(Clone, Default)]
pub(crate) struct PlayerManager {
    state: Rc<RefCell<ManagerState>>,
}

impl PlayerManager {
    pub(crate) fn new() -> Self {
        let manager = Self::default();
        let state = Rc::downgrade(&manager.state);
        manager
            .services()
            .plugins
            .bind_player_launcher(move |owner, ticket| {
                let application = state.upgrade().ok_or("The application has closed")?;
                let preferences =
                    crate::platform::preferences_path().map_err(|error| error.to_string())?;
                let loaded = crate::preference_load::load(&preferences)
                    .map_err(|error| error.to_string())?;
                let id = PlayerManager { state: application }.open_new_player(
                    owner,
                    InitialMedia::for_plugin(ticket),
                    loaded,
                )?;
                let state = state.clone();
                Ok(Box::new(move || {
                    if let Some(state) = state.upgrade() {
                        close_player(&state, id, PlayerClose::Player { was_visible: false });
                    }
                }))
            });
        let launcher = Rc::downgrade(&manager.state);
        {
            let history = Rc::downgrade(&manager.services().history);
            manager.services().plugins.bind_shortcut_owner(move || {
                let (app, _) = history.upgrade()?.browser_destination()?;
                Some(app.as_weak())
            });
        }
        let open_url = launcher.clone();
        manager.services().open_url.bind(move |owner, stream| {
            let state = open_url.upgrade().ok_or("Riina is closing")?;
            let path = crate::platform::preferences_path().map_err(|error| error.to_string())?;
            let loaded = crate::preference_load::load(&path).map_err(|error| error.to_string())?;
            let media = InitialMedia {
                stream: Some(stream),
                ..InitialMedia::default()
            };
            PlayerManager { state }
                .open_new_player(owner, media, loaded)
                .map(|_| ())
                .map_err(String::from)
        });
        let on_close = launcher.clone();
        manager.services().history.bind(
            move |window, mut media| {
                let state = launcher.upgrade().ok_or("Riina is closing")?;
                let prefs =
                    crate::platform::preferences_path().map_err(|error| error.to_string())?;
                let loaded =
                    crate::preference_load::load(&prefs).map_err(|error| error.to_string())?;
                if !loaded.preferences.resume_last_position {
                    media.resume_position = None;
                }
                PlayerManager { state }
                    .open_new_player(Some(window), media, loaded)
                    .map(|_| ())
                    .map_err(String::from)
            },
            move || {
                if let Some(state) = on_close.upgrade() {
                    finish_after_auxiliary_close(&state);
                }
            },
        );
        let state = Rc::downgrade(&manager.state);
        application_lifecycle::bind_auxiliary_close(
            &manager.services(),
            Rc::new(move || {
                if let Some(state) = state.upgrade() {
                    finish_after_auxiliary_close(&state);
                }
            }),
        );
        manager
    }

    pub(crate) fn services(&self) -> ApplicationServices {
        self.state.borrow().services.clone()
    }

    pub(crate) fn open_startup_players(
        &self,
        first: &PlayerWindow,
        players: impl Iterator<Item = InitialMedia>,
        loaded: &LoadedPreferences,
    ) -> Result<(), String> {
        for media in players {
            self.open_new_player(Some(first), media, loaded.clone())?;
        }
        Ok(())
    }

    pub(crate) fn register_activation(
        &self,
        inbox: &crate::browser_links::Inbox,
    ) -> crate::browser_links::Registration {
        let state = Rc::downgrade(&self.state);
        inbox.register(move |activation| {
            use crate::browser_links::Delivery;

            let Some(state) = state.upgrade() else { return };
            match activation {
                Delivery::Link(link) => {
                    if let Err(error) = (PlayerManager { state }).open_browser_link(link) {
                        crate::diagnostics::warn!("Could not open browser link: {error}");
                    }
                }
                #[cfg(not(target_os = "macos"))]
                Delivery::Documents(documents) => PlayerManager { state }
                    .open_application_selection(
                        documents.paths,
                        document_open::ApplicationOpen::Desktop {
                            #[cfg(not(any(windows, target_os = "macos")))]
                            activation: documents.activation,
                        },
                    ),
            }
        })
    }

    pub(crate) fn attach(
        &self,
        app: &PlayerWindow,
        welcome: Option<WelcomeWindow>,
        session: UiSession,
    ) -> u64 {
        let managed_welcome = welcome.as_ref().map(WelcomeWindow::clone_strong);
        let id = {
            let mut state = self.state.borrow_mut();
            state.next_id = state.next_id.wrapping_add(1).max(1);
            let id = state.next_id;
            let stopped = Rc::downgrade(&self.state);
            session.bind_stop(move |request| {
                let state = stopped.clone();
                slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                    if let Some(state) = state.upgrade() {
                        finish_stop(&state, id, request);
                    }
                });
            });
            state.lifecycle.player_attached();
            state.players.push(Rc::new(ManagedPlayer {
                id,
                session,
                welcome: managed_welcome,
                app: app.clone_strong(),
            }));
            id
        };

        let state = Rc::downgrade(&self.state);
        let owner = app.as_weak();
        app.on_open_player_requested(move |paths, reference, position, explicit_playlist| {
            let Some(state) = state.upgrade() else { return };
            let Some(owner) = owner.upgrade() else { return };
            if !owner.get_player_manager_ready() || state.borrow().quitting {
                return;
            }
            let media = InitialMedia::for_window_selection(&paths, position, explicit_playlist);
            if let Err(error) =
                (PlayerManager { state }).open_player(&owner, media, reference.as_str())
            {
                crate::diagnostics::notice(&owner, error.to_string());
            }
        });

        let state = Rc::downgrade(&self.state);
        let closing_player = app.as_weak();
        app.menu_actions().on_close_player(move || {
            let was_visible = closing_player.upgrade().is_some_and(|app| {
                crate::platform::player_screen::remember(&app, app.window());
                app.window().is_visible()
            });
            schedule_close(state.clone(), id, PlayerClose::Player { was_visible });
        });
        let state = Rc::downgrade(&self.state);
        app.menu_actions()
            .on_quit_riina(move || schedule_quit(state.clone()));
        let state = Rc::downgrade(&self.state);
        let owner = app.as_weak();
        app.menu_actions()
            .on_create_welcome_window(move || schedule_welcome(state.clone(), Some(owner.clone())));
        let state = Rc::downgrade(&self.state);
        let owner = app.as_weak();
        app.menu_actions().on_bring_all_to_front(move || {
            let (Some(state), Some(owner)) = (state.upgrade(), owner.upgrade()) else {
                return;
            };
            PlayerManager { state }.bring_all_to_front(&owner);
        });
        if let Some(welcome) = welcome {
            let state = Rc::downgrade(&self.state);
            let owner = app.as_weak();
            welcome.window().on_close_requested(move || {
                if owner
                    .upgrade()
                    .is_some_and(|app| app.dialog_state().get_dialog_open())
                {
                    return CloseRequestResponse::KeepWindowShown;
                }
                schedule_close(state.clone(), id, PlayerClose::Welcome);
                CloseRequestResponse::HideWindow
            });
        }
        app.set_player_manager_ready(true);
        id
    }

    pub(crate) fn save_all(&self) -> Result<(), Box<dyn std::error::Error>> {
        for player in &self.state.borrow().players {
            player.session.save(&player.app)?;
        }
        Ok(())
    }
}

impl PlayerManager {
    fn open_browser_link(&self, link: crate::browser_links::Link) -> Result<(), PlayerOpenError> {
        if self.state.borrow().quitting {
            return Err("Riina is closing".into());
        }
        let active = self.state.borrow().services.history.browser_destination();
        if let Some((app, display)) = &active
            && link.reuse_window(app)
            && let Some(target) = self
                .state
                .borrow()
                .players
                .iter()
                .find(|player| std::ptr::eq(player.app.window(), app.window()))
        {
            display.reveal(app)?;
            display.focus(app);
            return Ok(target.session.open_browser_link(app, link)?);
        }
        let path = crate::platform::preferences_path()?;
        let loaded = crate::preference_load::load(&path)?;
        let owner = active.as_ref().map(|(app, _)| app);
        self.open_new_player(owner, link.initial_media(), loaded)?;
        Ok(())
    }

    fn bring_all_to_front(&self, owner: &PlayerWindow) {
        let mut windows = self
            .state
            .borrow()
            .players
            .iter()
            .filter_map(|player| {
                let is_owner = std::ptr::eq(player.app.window(), owner.window());
                let display = super::surface::PlayerDisplay {
                    welcome: player.welcome.as_ref().map(ComponentHandle::as_weak),
                    host: None,
                };
                display
                    .switchable(&player.app)
                    .map(|window| (is_owner, window))
            })
            .collect::<Vec<_>>();
        // Bringing other players forward should leave the initiating player on top
        // without showing the hidden playback frame behind a Welcome window.
        windows.sort_by_key(|(is_owner, _)| *is_owner);
        for (_, window) in windows {
            window.focus();
        }
    }

    fn open_player(
        &self,
        owner: &PlayerWindow,
        media: InitialMedia,
        reference: &str,
    ) -> Result<(), PlayerOpenError> {
        if media.files.is_empty() {
            return Err("No media was selected for the new player".into());
        }
        let preferences_path = crate::platform::preferences_path()?;
        let loaded = crate::preference_load::load(&preferences_path)?;
        if let Some(player) = self.existing_player(reference, &loaded.preferences) {
            show_and_focus(&player, owner);
            crate::diagnostics::notice(owner, "The selected media is already open.");
            return Ok(());
        }
        self.open_new_player(Some(owner), media, loaded)?;
        Ok(())
    }

    fn existing_player(
        &self,
        reference: &str,
        preferences: &riina_core::Preferences,
    ) -> Option<PlayerWindow> {
        let state = self.state.borrow();
        let index = crate::media_open::duplicate_player(
            reference,
            preferences.allow_duplicate_players,
            state
                .players
                .iter()
                .map(|player| crate::media_open::current_media(&player.app)),
        )?;
        Some(state.players[index].app.clone_strong())
    }

    fn open_new_player<Owner: ComponentHandle + 'static>(
        &self,
        owner: Option<&Owner>,
        media: InitialMedia,
        loaded: LoadedPreferences,
    ) -> Result<u64, PlayerOpenError> {
        if self.state.borrow().quitting {
            return Err("Riina is closing".into());
        }
        if media.can_use_open_engine() {
            let idle = self
                .state
                .borrow()
                .players
                .iter()
                .filter_map(|player| {
                    let display = super::surface::PlayerDisplay {
                        welcome: player.welcome.as_ref().map(ComponentHandle::as_weak),
                        host: None,
                    };
                    let target = player.session.idle_media_target(&player.app, display)?;
                    Some((player.id, target, player.session.is_parked()))
                })
                .min_by_key(|(_, _, parked)| *parked);
            if let Some((id, target, _)) = idle {
                target.open(media)?;
                self.state.borrow_mut().lifecycle.player_attached();
                return Ok(id);
            }
        }
        let hidden = media.managed.is_some() && media.files.is_empty();
        let disable_animation = media
            .managed
            .as_ref()
            .is_some_and(|ticket| ticket.options.disable_window_animation);
        let app = crate::platform::startup::new_shared_player()?;
        let media_geometry = crate::window_aspect::MediaGeometry::default();
        let services = self.state.borrow().services.clone();
        let session = crate::player_ui::configure_player(
            &app,
            None,
            media,
            None,
            loaded,
            media_geometry,
            services,
        )
        .map_err(|error| error.to_string())?;
        let id = self.attach(&app, None, session);
        if !hidden && let Err(error) = show_opened_player(&app, owner, disable_animation) {
            close_player(&self.state, id, PlayerClose::Player { was_visible: false });
            return Err(error);
        }
        Ok(id)
    }
}

fn show_and_focus(window: &(impl ComponentHandle + 'static), owner: &PlayerWindow) {
    if let Err(error) = crate::platform::show_window(window) {
        crate::diagnostics::report(owner, format!("Could not show a player window: {error}"));
        return;
    }
    window.window().with_winit_window(|window| {
        window.set_minimized(false);
        window.focus_window();
    });
}

fn show_opened_player(
    app: &PlayerWindow,
    owner: Option<&(impl ComponentHandle + 'static)>,
    disable_animation: bool,
) -> Result<(), PlayerOpenError> {
    crate::platform::show_window(app)?;
    if disable_animation {
        crate::platform::window_sizing::disable_plugin_window_animation(app.window());
    }
    let initial_position = app.window_sizing().get_initial_window_position_enabled();
    if let Some(owner) = owner {
        crate::platform::center_player_window_for_owner(app, owner, initial_position);
    } else {
        crate::platform::center_player_window(app, initial_position);
    }
    Ok(())
}
