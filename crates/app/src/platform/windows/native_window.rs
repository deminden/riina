//! Native video owns a host HWND; the shared player UI owns its transparent popup.
mod application;
mod concealment;
mod events;
mod material_watch;
mod menu_actions;
mod menus;
mod music_mode;
mod placement;
mod session_end;
mod surfaces;
mod visibility;
use crate::repeating_timer::RepeatingTimer;
use crate::ui_binding::bind;
use crate::{
    NativeVideoHost, PlayerWindow,
    player_ui::{ApplicationServices, InitialMedia, UiSession, configure_player},
    preference_load::LoadedPreferences,
};
pub(crate) use application::gather_selection;
use application::{Backend, WindowActions};
use concealment::Concealment;
pub(crate) use concealment::conceal_until_sized;
use placement::{StartupCenter, center_host_in_work_area};
use slint::{
    ComponentHandle,
    winit_030::{WinitWindowAccessor, winit},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};
use surfaces::{align, enable_video_transparency};
pub(crate) fn run(
    players: impl Iterator<Item = InitialMedia>,
    loaded: LoadedPreferences,
    browser: &crate::browser_links::Inbox,
) -> Result<(), Box<dyn std::error::Error>> {
    let launches = players.map(|media| NativeLaunch {
        media,
        owner_center: None,
        loaded: loaded.clone(),
    });
    application::run(launches, browser)
}

struct NativeLaunch {
    media: InitialMedia,
    owner_center: Option<riina_core::window_resize::ScreenPoint>,
    loaded: LoadedPreferences,
}

type Slot<T> = Rc<RefCell<Option<T>>>;

struct NativePlayer {
    startup_task: Slot<slint::JoinHandle<()>>,
    opening_before_chrome: Slot<String>,
    focus_on_realization: Rc<Cell<bool>>,
    placement: StartupCenter,
    concealment: Concealment,
    menu_focus: Rc<Cell<bool>>,
    menu_lifecycle: Slot<super::menu_focus::MenuFocus>,
    resize_filter: Slot<crate::window_aspect::WindowEventFilter>,
    pip_controller: Slot<Rc<RefCell<super::pip::Controller>>>,
    session: Slot<UiSession>,
    smoke: Slot<super::package_smoke::SmokeRun>,
    welcome_window: Slot<crate::WelcomeWindow>,
    visibility_monitor: Slot<visibility::VisibilityMonitor>,
    material_policy_timer: Rc<RepeatingTimer>,
    display_color_timer: Rc<RepeatingTimer>,
    overlay_hidden_for_alignment: Rc<Cell<bool>>,
    surface_alignment_timer: Rc<RepeatingTimer>,
    chrome: Slot<PlayerWindow>,
    // Keep the window alive through the cleanup of earlier fields on an error.
    host: NativeVideoHost,
}

impl NativePlayer {
    fn create_host(media: &InitialMedia) -> Result<Self, slint::PlatformError> {
        let host = NativeVideoHost::new()?;
        host.set_bring_all_to_front_available(true);
        host.set_display_title("riina".into());
        Ok(Self {
            host,
            chrome: Default::default(),
            welcome_window: Default::default(),
            visibility_monitor: Default::default(),
            session: Default::default(),
            pip_controller: Default::default(),
            smoke: Default::default(),
            resize_filter: Default::default(),
            surface_alignment_timer: Default::default(),
            overlay_hidden_for_alignment: Default::default(),
            material_policy_timer: Default::default(),
            display_color_timer: Default::default(),
            menu_lifecycle: Default::default(),
            menu_focus: Default::default(),
            placement: Default::default(),
            concealment: Default::default(),
            startup_task: Default::default(),
            opening_before_chrome: Rc::new(RefCell::new(
                media.opening_reference().map(str::to_owned),
            )),
            focus_on_realization: Default::default(),
        })
    }

    /// Bring the frame forward now, or as soon as Windows has created it.
    fn bring_forward(&self) {
        if self.host.window().with_winit_window(focus_host).is_none() {
            self.focus_on_realization.set(true);
        }
    }

    fn start(
        &self,
        launch: NativeLaunch,
        backend: Backend,
        actions: WindowActions,
        application_services: ApplicationServices,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let NativeLaunch {
            media,
            owner_center,
            loaded,
        } = launch;
        let startup_display = owner_center.or_else(crate::platform::player_screen::saved_origin);
        let managed_ticket = media.managed.clone();
        let first = FirstWindow::new(&actions, &loaded, &media);
        let disable_animation = media
            .managed
            .as_ref()
            .is_some_and(|ticket| ticket.options.disable_window_animation);
        let weak_host = self.host.as_weak();
        let startup_chrome = self.chrome.clone();
        let opening_before_chrome = self.opening_before_chrome.clone();
        let focus_on_realization = self.focus_on_realization.clone();
        let startup_welcome = self.welcome_window.clone();
        let startup_session = self.session.clone();
        let startup_pip = self.pip_controller.clone();
        let startup_smoke = self.smoke.clone();
        let startup_resize_filter = self.resize_filter.clone();
        let startup_surface_alignment_timer = self.surface_alignment_timer.clone();
        let startup_overlay_hidden = self.overlay_hidden_for_alignment.clone();
        let startup_material_policy_timer = self.material_policy_timer.clone();
        let startup_display_color_timer = self.display_color_timer.clone();
        let startup_visibility_monitor = self.visibility_monitor.clone();
        let startup_menu_lifecycle = self.menu_lifecycle.clone();
        let startup_menu_focus = self.menu_focus.clone();
        let placement = self.placement.clone();
        let concealment = self.concealment.clone();
        let opens_media = media.requests_playback();
        self.install_close_handler(actions.clone());
        conceal_host(&self.host, &concealment)?;
        self.host.show()?;
        let startup = slint::spawn_local(async move {
            let Some(host) = weak_host.upgrade() else {
                return;
            };
            let result = async {
                let window = host.window().winit_window().await?;
                initialize_host_frame(
                    &host,
                    &window,
                    startup_display,
                    disable_animation,
                    &focus_on_realization,
                );
                material_watch::install(&host, &window, &startup_material_policy_timer);
                let presentation = super::NativePresentation::new(window, host.as_weak())
                    .map_err(std::io::Error::other)?;
                let video_hwnd = presentation.owner_handle();
                // Slint captures the attributes hook when creating the component adapter.
                // Construct only after its owner HWND exists, as in the verified probe.
                let app = backend.create_controls(video_hwnd)?;
                app.set_native_video(true);
                app.appearance()
                    .set_system_materials_enabled(super::materials::native_materials_enabled());
                connect_video_surfaces(
                    &host,
                    &app,
                    video_hwnd,
                    [
                        &startup_surface_alignment_timer,
                        &startup_material_policy_timer,
                        &startup_display_color_timer,
                    ],
                    &startup_overlay_hidden,
                    &startup_visibility_monitor,
                );
                placement.watch_initial_media(&host, &app, startup_display);
                music_mode::install(&host, &app, &startup_menu_lifecycle);
                restore_recreated_chrome(&host, &app, &concealment)?;
                let welcome = first.welcome.then(crate::WelcomeWindow::new).transpose()?;
                if let Some(welcome) = &welcome {
                    actions.bind_welcome_close(&app, welcome);
                }
                // Slint stores one event hook per window. Return the aspect filter
                // to our owner router so it cannot replace alignment/focus handling.
                let media_geometry = placement.media_geometry();
                *startup_resize_filter.borrow_mut() = Some(
                    crate::window_aspect::connect_with_target(&app, Some(&host), &media_geometry),
                );
                install_menu_lifecycle(
                    &host,
                    &app,
                    presentation.owner_handle(),
                    &startup_menu_lifecycle,
                    startup_menu_focus,
                )?;
                let configured = configure_player(
                    &app,
                    Some(presentation),
                    media,
                    welcome.as_ref(),
                    loaded,
                    media_geometry,
                    application_services.clone(),
                )?;
                let stop_actions = actions.clone();
                configured.bind_stop(move |request| stop_actions.playback_stopped(request));
                placement.refresh_position_policy(&app);
                let commands = configured
                    .player()
                    .ok_or("The player engine was not initialized")?
                    .command_sender();
                *startup_pip.borrow_mut() = Some(install_pip(
                    &host,
                    &app,
                    video_hwnd,
                    commands,
                    &startup_visibility_monitor,
                )?);
                menu_actions::install_playback(&host, &app);
                *startup_session.borrow_mut() = Some(configured);
                actions.bind(&app);
                *startup_chrome.borrow_mut() = Some(app.clone_strong());
                opening_before_chrome.borrow_mut().take();
                let _controls = show_chrome(&host, &app, &startup_menu_lifecycle).await?;
                // The native host otherwise keeps Winit's default placement until
                // playback loads. That leaves idle launches and cancelled open
                // dialogs stranded at the OS-selected (often top-left) position.
                placement.schedule(host.as_weak(), app.as_weak(), startup_display);
                if welcome.is_none() && first.file_panel {
                    app.menu_actions().invoke_open_file();
                }
                surfaces::align_realized_overlay(&host, &app).await?;
                if let Some(welcome) = &welcome {
                    show_welcome(&host, &app, welcome)?;
                }
                hide_while_waiting(&host, &app, managed_ticket.as_deref())?;
                if actions.is_initial_window() {
                    application_services.present_release_highlights(&app, welcome.as_ref());
                    *startup_smoke.borrow_mut() = super::package_smoke::start(&app, &host);
                }
                *startup_welcome.borrow_mut() = welcome;
                if opens_media {
                    concealment.reveal_when_sized(&host, &app);
                } else {
                    concealment.reveal(&host, &app);
                }
                app.window().request_redraw();
                Ok::<(), Box<dyn std::error::Error>>(())
            }
            .await;
            if let Err(error) = result {
                actions.startup_failed(error);
            }
        })?;
        *self.startup_task.borrow_mut() = Some(startup);
        self.install_event_filter(startup_display);
        Ok(())
    }

    fn install_event_filter(&self, owner_center: Option<riina_core::window_resize::ScreenPoint>) {
        events::install_filter(
            &self.host,
            events::FilterInputs {
                event_chrome: self.chrome.clone(),
                event_overlay_hidden: self.overlay_hidden_for_alignment.clone(),
                event_placement: self.placement.clone(),
                event_center_host: self.host.as_weak(),
                owner_center,
                alignment: self.surface_alignment_timer.clone(),
                resize_filter: self.resize_filter.clone(),
            },
        );
    }

    fn install_close_handler(&self, actions: WindowActions) {
        let chrome = self.chrome.clone();
        self.host.window().on_close_requested(move || {
            if !chrome
                .borrow()
                .as_ref()
                .is_some_and(|app| app.dialog_state().get_dialog_open())
            {
                actions.close();
            }
            slint::CloseRequestResponse::KeepWindowShown
        });
    }

    fn finish(&self) {
        if let Some(startup) = self.startup_task.borrow_mut().take() {
            startup.abort();
        }
        // Saving and joining the decoder can take a while on a busy disk.
        if let Some(app) = self.chrome.borrow().as_ref() {
            super::curtain::set_cloaked(app.window(), true);
        }
        super::curtain::set_cloaked(self.host.window(), true);
        drop(self.smoke.borrow_mut().take());
        drop(self.visibility_monitor.borrow_mut().take());
        self.surface_alignment_timer.stop();
        self.material_policy_timer.stop();
        self.display_color_timer.stop();
        drop(self.menu_lifecycle.borrow_mut().take());
        let app = self.chrome.borrow_mut().take();
        if let Some(app) = &app {
            crate::platform::player_screen::remember(app, self.host.window());
            app.set_player_manager_ready(false);
        }
        close(&self.session, &self.pip_controller, app.as_ref());
        if let Some(welcome) = self.welcome_window.borrow_mut().take() {
            // A window that is already closing has nothing left to hide.
            let _ = welcome.hide();
        }
        if let Some(app) = app {
            // A window that is already closing has nothing left to hide.
            let _ = app.hide();
        }
        // A window that is already closing has nothing left to hide.
        let _ = self.host.hide();
    }
}

/// What a freshly launched player opens first, decided by its origin and the launch action.
struct FirstWindow {
    welcome: bool,
    file_panel: bool,
}

impl FirstWindow {
    fn new(actions: &WindowActions, loaded: &LoadedPreferences, media: &InitialMedia) -> Self {
        let launch = loaded.preferences.action_after_launch;
        let supplied = media.requests_playback();
        let unmanaged = media.managed.is_none();
        Self {
            welcome: unmanaged && (actions.opens_welcome() || launch.show_welcome(supplied)),
            file_panel: unmanaged && launch.open_file_panel(supplied),
        }
    }
}

fn install_pip(
    host: &NativeVideoHost,
    app: &PlayerWindow,
    video_hwnd: isize,
    commands: riina_mpv::CommandSender,
    visibility_monitor: &Slot<visibility::VisibilityMonitor>,
) -> std::io::Result<Rc<RefCell<super::pip::Controller>>> {
    let pip = super::pip::Controller::install(app, host, video_hwnd, commands)
        .map_err(std::io::Error::other)?;
    if let Some(monitor) = visibility_monitor.borrow().as_ref() {
        monitor.on_minimized(super::pip::Controller::owner_minimize_handler(&pip));
    }
    Ok(pip)
}

/// Keep a managed player hidden until its plugin gives it media.
fn hide_while_waiting(
    host: &NativeVideoHost,
    app: &PlayerWindow,
    ticket: Option<&crate::plugins::plugin_players::Ticket>,
) -> Result<(), slint::PlatformError> {
    if ticket.is_some_and(crate::plugins::plugin_players::Ticket::is_waiting_for_media) {
        app.hide()?;
        // mpv retains the realized HWND while the managed player is idle.
        host.window()
            .with_winit_window(|window| window.set_visible(false));
    }
    Ok(())
}

fn initialize_host_frame(
    host: &NativeVideoHost,
    window: &winit::window::Window,
    startup_display: Option<riina_core::window_resize::ScreenPoint>,
    disable_animation: bool,
    focus_on_realization: &Cell<bool>,
) {
    if disable_animation {
        crate::platform::window_sizing::disable_plugin_window_animation(host.window());
    }
    // Apply the initial placement before the frame receives deferred focus.
    center_host_in_work_area(window, startup_display);
    if focus_on_realization.replace(false) {
        focus_host(window);
    }
    window.set_min_inner_size(Some(winit::dpi::LogicalSize::new(285.0, 120.0)));
}

fn focus_host(window: &winit::window::Window) {
    window.set_minimized(false);
    window.focus_window();
}

fn conceal_host(host: &NativeVideoHost, concealment: &Concealment) -> std::io::Result<()> {
    let concealment = concealment.clone();
    let weak = host.as_weak();
    // Slint renders once between creating a window and showing it.
    host.window()
        .set_rendering_notifier(move |state, _| {
            if matches!(state, slint::RenderingState::RenderingSetup)
                && let Some(host) = weak.upgrade()
            {
                concealment.conceal(host.window());
            }
        })
        .map_err(std::io::Error::other)
}

fn restore_recreated_chrome(
    host: &NativeVideoHost,
    app: &PlayerWindow,
    concealment: &Concealment,
) -> Result<(), std::io::Error> {
    let concealment = concealment.clone();
    let recreated_app = app.as_weak();
    let recreated_host = host.as_weak();
    app.window()
        .set_rendering_notifier(move |state, _| {
            if matches!(state, slint::RenderingState::RenderingSetup) {
                if let Some(app) = recreated_app.upgrade() {
                    concealment.conceal(app.window());
                }
                let weak_app = recreated_app.clone();
                let weak_host = recreated_host.clone();
                // Welcome/dialog recovery can destroy and recreate the
                // chrome HWND. Restore each realized surface, after renderer
                // setup has released its internal borrows.
                // The window may close before deferred UI work can be delivered.
                let _ = slint::invoke_from_event_loop(move || {
                    if let (Some(app), Some(host)) = (weak_app.upgrade(), weak_host.upgrade()) {
                        app.window().with_winit_window(|window| {
                            if let Err(error) = enable_video_transparency(window) {
                                crate::diagnostics::notice(&app, error);
                            }
                        });
                        align(host.window(), &app);
                    }
                });
            }
        })
        .map_err(std::io::Error::other)
}

fn install_menu_lifecycle(
    host: &NativeVideoHost,
    app: &PlayerWindow,
    menu_handle: isize,
    lifecycle: &Slot<super::menu_focus::MenuFocus>,
    focus: Rc<Cell<bool>>,
) -> Result<(), std::io::Error> {
    *lifecycle.borrow_mut() = Some(
        super::menu_focus::MenuFocus::install(menu_handle, app.as_weak(), focus)
            .map_err(std::io::Error::other)?,
    );
    if let Some(menu) = lifecycle.borrow().as_ref() {
        menu.set_visible(!app.get_fullscreen() && !app.music_mode_state().get_music_mode())
            .map_err(std::io::Error::other)?;
    }
    let fullscreen_menu = lifecycle.clone();
    let fullscreen_host = host.as_weak();
    let fullscreen_app = app.as_weak();
    host.on_set_fullscreen_window(move |fullscreen| {
        let (Some(host), Some(app)) = (fullscreen_host.upgrade(), fullscreen_app.upgrade()) else {
            return false;
        };
        if let Some(menu) = fullscreen_menu.borrow().as_ref()
            && let Err(error) =
                menu.set_visible(!fullscreen && !app.music_mode_state().get_music_mode())
        {
            crate::diagnostics::notice(&app, error.to_string());
            return false;
        }
        host.set_fullscreen_mode(fullscreen);
        host.window().set_fullscreen(fullscreen);
        true
    });
    let keyboard_host = host.as_weak();
    let keyboard_app = app.as_weak();
    app.control_actions().on_open_application_menu(move || {
        if let Some(_host) = keyboard_host.upgrade()
            && let Err(error) = super::menu_focus::request(menu_handle)
            && let Some(app) = keyboard_app.upgrade()
        {
            crate::diagnostics::notice(&app, error.to_string());
        }
    });
    menus::install(host, app);
    menu_actions::install(host, app);
    Ok(())
}

fn connect_video_surfaces(
    host: &NativeVideoHost,
    app: &PlayerWindow,
    video_hwnd: isize,
    timers: [&Rc<RepeatingTimer>; 3],
    overlay_hidden: &Rc<Cell<bool>>,
    monitor: &Slot<visibility::VisibilityMonitor>,
) {
    let [alignment, _, display_color] = timers;
    surfaces::watch_alignment(host, app, alignment, overlay_hidden);
    super::presentation::watch_display_color(host, app, display_color);
    match visibility::VisibilityMonitor::install(video_hwnd, timers) {
        Ok(watcher) => *monitor.borrow_mut() = Some(watcher),
        Err(error) => crate::diagnostics::warn!("{error}"),
    }
    bind!(
        window(host),
        app,
        on_window_title_changed,
        [],
        |host, title| {
            host.set_display_title(title);
        }
    );
}

async fn show_chrome(
    host: &NativeVideoHost,
    app: &PlayerWindow,
    lifecycle: &Slot<super::menu_focus::MenuFocus>,
) -> Result<Arc<winit::window::Window>, Box<dyn std::error::Error>> {
    // The shared controls are a separate transparent HWND layered over
    // the native video host. Give it the host's realized bounds before
    // its first show so Winit never exposes it at its default position.
    align(host.window(), app);
    app.show()?;
    // The controls HWND is created lazily. Attach routing only after
    // realization, while the framed owner's menu guard retains it.
    let controls = app.window().winit_window().await?;
    if let Some(menu) = lifecycle.borrow_mut().as_mut() {
        menu.attach_controls(app.window())
            .map_err(std::io::Error::other)?;
    }
    Ok(controls)
}

fn show_welcome(
    host: &NativeVideoHost,
    app: &PlayerWindow,
    welcome: &crate::WelcomeWindow,
) -> Result<(), slint::PlatformError> {
    app.hide()?;
    // A visible native host owns the menu/video surface and would
    // cover the independent welcome window with its black idle frame.
    crate::auxiliary_windows::frame_autosave::show_welcome(welcome, app)?;
    crate::platform::apply_window_material(welcome, crate::platform::SurfaceRole::Welcome);
    // NativePresentation retains the Winit handle for mpv's HWND
    // lifetime, so hide the OS surface directly instead of asking
    // Slint to destroy a still-referenced adapter window.
    host.window()
        .with_winit_window(|window| window.set_visible(false));
    Ok(())
}

fn close(
    session: &RefCell<Option<UiSession>>,
    pip: &RefCell<Option<Rc<RefCell<super::pip::Controller>>>>,
    app: Option<&PlayerWindow>,
) {
    if let Some(app) = app {
        app.invoke_window_will_close();
    }
    if let Some(controller) = pip.borrow_mut().take() {
        super::pip::Controller::shutdown(controller);
    }
    if let Some(app) = app {
        app.invoke_dismiss_font_picker();
    }
    if let Some(mut session) = session.borrow_mut().take() {
        if let Some(app) = app
            && let Err(error) = session.save(app)
        {
            crate::diagnostics::warn!("Preferences were not saved: {error}");
        }
        // Callbacks retain only senders. Dropping this sole owner joins the VO worker
        // before either HWND disappears; no orphan decoder can use a destroyed host.
        session.release_player();
    }
}
