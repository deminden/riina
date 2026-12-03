//! Own independent shared-renderer player windows for the application lifetime.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) mod document_open;
#[cfg(target_os = "macos")]
pub(crate) mod launch;
mod lifecycle;

use self::lifecycle::{EmptyAction, WindowLifecycle};
use crate::{
    PlayerWindow, WelcomeWindow,
    platform::application_lifecycle::{self, ClosedWindow, LastWindowAction},
    player_ui::{ApplicationServices, InitialMedia, UiSession},
    preference_load::LoadedPreferences,
};
use riina_ui::PlayerMenuActions;
use slint::{CloseRequestResponse, ComponentHandle, Model, winit_030::WinitWindowAccessor};
use std::{
    cell::RefCell,
    ffi::OsString,
    rc::{Rc, Weak},
};

struct ManagedPlayer {
    id: u64,
    session: UiSession,
    welcome: Option<WelcomeWindow>,
    app: PlayerWindow,
}

#[derive(Clone, Copy)]
enum PlayerClose {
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
            .global::<riina_ui::PlayerSidebarActions>()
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
                .global::<riina_ui::PlayerRenderedVideo>()
                .set_video_frame(slint::Image::default());
            self.app.set_engine_ready(false);
            if let Err(error) = self.app.hide() {
                crate::diagnostics::warn!("Could not hide the closing player window: {error}");
            }
        }
    }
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
                let id = open_new_player(
                    &application,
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
            open_new_player(&state, owner, media, loaded).map(|_| ())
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
                open_new_player(&state, Some(window), media, loaded).map(|_| ())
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
            open_new_player(&self.state, Some(first), media, loaded.clone())?;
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
                    if let Err(error) = open_browser_link(&state, link) {
                        crate::diagnostics::warn!("Could not open browser link: {error}");
                    }
                }
                #[cfg(target_os = "linux")]
                Delivery::Documents(documents) => PlayerManager { state }
                    .open_application_selection(
                        documents.paths,
                        document_open::ApplicationOpen::Desktop {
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
            let paths = paths
                .iter()
                .map(|path| OsString::from(path.as_str()))
                .collect::<Vec<_>>();
            let resume_position =
                (position.is_finite() && position >= 0.0).then_some(f64::from(position));
            let media = InitialMedia {
                files: paths,
                resume_position,
                explicit_playlist,
                ..InitialMedia::default()
            };
            if let Err(error) = open_player(&state, &owner, media, reference.as_str()) {
                owner.set_status(error.into());
            }
        });

        let state = Rc::downgrade(&self.state);
        let closing_player = app.as_weak();
        app.global::<PlayerMenuActions>().on_close_player(move || {
            let was_visible = closing_player.upgrade().is_some_and(|app| {
                crate::platform::player_screen::remember(&app, app.window());
                app.window().is_visible()
            });
            schedule_close(state.clone(), id, PlayerClose::Player { was_visible });
        });
        let state = Rc::downgrade(&self.state);
        app.global::<PlayerMenuActions>()
            .on_quit_riina(move || schedule_quit(state.clone()));
        let state = Rc::downgrade(&self.state);
        let owner = app.as_weak();
        app.global::<PlayerMenuActions>()
            .on_create_welcome_window(move || schedule_welcome(state.clone(), Some(owner.clone())));
        let state = Rc::downgrade(&self.state);
        let owner = app.as_weak();
        app.global::<PlayerMenuActions>()
            .on_bring_all_to_front(move || {
                let (Some(state), Some(owner)) = (state.upgrade(), owner.upgrade()) else {
                    return;
                };
                bring_all_to_front(&state, &owner);
            });
        if let Some(welcome) = welcome {
            let state = Rc::downgrade(&self.state);
            let owner = app.as_weak();
            welcome.window().on_close_requested(move || {
                if owner.upgrade().is_some_and(|app| {
                    app.global::<riina_ui::PlayerDialogState>()
                        .get_dialog_open()
                }) {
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

fn open_browser_link(
    state: &Rc<RefCell<ManagerState>>,
    link: crate::browser_links::Link,
) -> Result<(), String> {
    if state.borrow().quitting {
        return Err("Riina is closing".into());
    }
    let active = state.borrow().services.history.browser_destination();
    if let Some((app, display)) = &active
        && link.reuse_window(app)
        && let Some(target) = state
            .borrow()
            .players
            .iter()
            .find(|player| std::ptr::eq(player.app.window(), app.window()))
    {
        display.reveal(app).map_err(|error| error.to_string())?;
        display.focus(app);
        return target.session.open_browser_link(app, link);
    }
    let path = crate::platform::preferences_path().map_err(|error| error.to_string())?;
    let loaded = crate::preference_load::load(&path).map_err(|error| error.to_string())?;
    let owner = active.as_ref().map(|(app, _)| app);
    open_new_player(state, owner, link.initial_media(), loaded)?;
    Ok(())
}

fn bring_all_to_front(state: &Rc<RefCell<ManagerState>>, owner: &PlayerWindow) {
    let mut windows = state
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

fn open_player(
    state: &Rc<RefCell<ManagerState>>,
    owner: &PlayerWindow,
    media: InitialMedia,
    reference: &str,
) -> Result<(), String> {
    if media.files.is_empty() {
        return Err("No media was selected for the new player".into());
    }
    let preferences_path =
        crate::platform::preferences_path().map_err(|error| error.to_string())?;
    let loaded =
        crate::preference_load::load(&preferences_path).map_err(|error| error.to_string())?;
    if let Some(player) = existing_player(state, reference, &loaded.preferences) {
        show_and_focus(&player, owner);
        owner.set_status("The selected media is already open.".into());
        return Ok(());
    }
    open_new_player(state, Some(owner), media, loaded)?;
    Ok(())
}

fn existing_player(
    state: &Rc<RefCell<ManagerState>>,
    reference: &str,
    preferences: &riina_core::Preferences,
) -> Option<PlayerWindow> {
    let state = state.borrow();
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
    state: &Rc<RefCell<ManagerState>>,
    owner: Option<&Owner>,
    media: InitialMedia,
    loaded: LoadedPreferences,
) -> Result<u64, String> {
    if state.borrow().quitting {
        return Err("Riina is closing".into());
    }
    if media.can_use_open_engine() {
        let idle = state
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
            state.borrow_mut().lifecycle.player_attached();
            return Ok(id);
        }
    }
    let hidden = media.managed.is_some() && media.files.is_empty();
    let disable_animation = media
        .managed
        .as_ref()
        .is_some_and(|ticket| ticket.options.disable_window_animation);
    let app = crate::platform::startup::new_shared_player().map_err(|error| error.to_string())?;
    let media_geometry = crate::window_aspect::MediaGeometry::default();
    let services = state.borrow().services.clone();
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
    let manager = PlayerManager {
        state: state.clone(),
    };
    let id = manager.attach(&app, None, session);
    if !hidden && let Err(error) = show_opened_player(&app, owner, disable_animation) {
        close_player(state, id, PlayerClose::Player { was_visible: false });
        return Err(error);
    }
    Ok(id)
}

fn show_opened_player(
    app: &PlayerWindow,
    owner: Option<&(impl ComponentHandle + 'static)>,
    disable_animation: bool,
) -> Result<(), String> {
    crate::platform::show_window(app).map_err(|error| error.to_string())?;
    if disable_animation {
        crate::platform::window_sizing::disable_plugin_window_animation(app.window());
    }
    let initial_position = app
        .global::<riina_ui::PlayerPreferences>()
        .get_initial_window_position_enabled();
    if let Some(owner) = owner {
        crate::platform::center_player_window_for_owner(app, owner, initial_position);
    } else {
        crate::platform::center_player_window(app, initial_position);
    }
    Ok(())
}

fn schedule_close(state: Weak<RefCell<ManagerState>>, id: u64, source: PlayerClose) {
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

fn schedule_welcome(state: Weak<RefCell<ManagerState>>, owner: Option<slint::Weak<PlayerWindow>>) {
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

fn schedule_quit(state: Weak<RefCell<ManagerState>>) {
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

fn close_player(state: &Rc<RefCell<ManagerState>>, id: u64, source: PlayerClose) {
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
        .global::<riina_ui::PlayerPreferences>()
        .get_quit_when_no_opened_window();
    drop(player);
    let closed = match source {
        PlayerClose::Player { .. } => ClosedWindow::Player,
        PlayerClose::Welcome => ClosedWindow::Welcome,
        PlayerClose::FailedWelcome => ClosedWindow::Retired,
    };
    after_player_disappeared(state, closed, player_was_visible, quit);
}

fn finish_stop(state: &Rc<RefCell<ManagerState>>, id: u64, request: u32) {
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
    let display = super::surface::PlayerDisplay {
        welcome: player.welcome.as_ref().map(ComponentHandle::as_weak),
        host: None,
    };
    if application_lifecycle::apply_stop_disposition(&services, &player.app, disposition)
        && retain
        && player.session.park_after_stop(&player.app, &display)
    {
        let quit = player
            .app
            .global::<riina_ui::PlayerPreferences>()
            .get_quit_when_no_opened_window();
        after_player_disappeared(state, ClosedWindow::Player, true, quit);
    } else {
        drop(player);
        close_player(state, id, PlayerClose::Player { was_visible: true });
    }
}

fn after_player_disappeared(
    state: &Rc<RefCell<ManagerState>>,
    closed: ClosedWindow,
    player_was_visible: bool,
    quit_when_empty: bool,
) {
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
        tools_visible,
        player_was_visible,
        closed,
        application_lifecycle::HAS_IDLE_MENU,
    );
    match action {
        EmptyAction::Wait | EmptyAction::IdleMenu => application_lifecycle::show_idle_menu(),
        EmptyAction::FinishClose(closed) => {
            finish_empty_application(state, quit_when_empty, closed)
        }
    }
}

fn finish_after_auxiliary_close(state: &Rc<RefCell<ManagerState>>) {
    let action = {
        let mut state = state.borrow_mut();
        if state.quitting || state.has_open_players() {
            return;
        }
        let tools_visible = application_lifecycle::auxiliary_is_visible(&state.services);
        state
            .lifecycle
            .after_barrier(tools_visible, application_lifecycle::HAS_IDLE_MENU)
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
        application_lifecycle::HAS_IDLE_MENU,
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
    let _ = slint::quit_event_loop();
}

fn show_welcome(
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
        crate::windows::frame_autosave::show_welcome(&welcome, owner.unwrap_or(&app))
    {
        close_player(state, id, PlayerClose::FailedWelcome);
        return Err(error.into());
    }
    crate::platform::enable_welcome_mica(&welcome);
    manager
        .services()
        .present_release_highlights(&app, Some(&welcome));
    Ok(())
}
