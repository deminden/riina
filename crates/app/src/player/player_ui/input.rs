//! Native input, focus registration and gesture state belong to one player window.
mod controller;
mod mouse;
mod scroll;
mod timeline;

pub(crate) use scroll::SeekGestures;
pub(super) use timeline::install as install_timeline;

use super::{embedded_input, playlist_drop, playlist_hover::PlaylistHover};
use crate::{PlayerWindow, platform};
use riina_core::Command;
use riina_ui::PlayerMenuActions;
use slint::{
    ComponentHandle,
    winit_030::{EventResult, WinitWindowAccessor, winit},
};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_PLAYER_WINDOW_REGISTRATION: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static PLAYER_WINDOWS: RefCell<Vec<(u64, slint::Weak<PlayerWindow>)>> = const { RefCell::new(Vec::new()) };
}

pub(super) struct PlayerWindowFocusRegistration {
    _focused: Rc<platform::PlayerFocus>,
    registry_id: u64,
}

impl Drop for PlayerWindowFocusRegistration {
    fn drop(&mut self) {
        PLAYER_WINDOWS.with(|registered| {
            registered
                .borrow_mut()
                .retain(|(id, _)| *id != self.registry_id);
        });
    }
}

fn install_window_events(
    app: &PlayerWindow,
    player: riina_mpv::CommandSender,
    playback: crate::PlaybackStore,
    scroll_input: Rc<scroll::Input>,
    native_host: Option<slint::Weak<crate::NativeVideoHost>>,
    mut handle_window_event: impl FnMut(&slint::Window, &winit::event::WindowEvent) -> EventResult
    + 'static,
) -> (Rc<slint::Timer>, PlayerWindowFocusRegistration) {
    let registry_id = NEXT_PLAYER_WINDOW_REGISTRATION.fetch_add(1, Ordering::Relaxed);
    PLAYER_WINDOWS.with(|registered| {
        registered.borrow_mut().push((registry_id, app.as_weak()));
    });
    let weak_app = app.as_weak();
    let drop_app = weak_app.clone();
    let timer_player = player.clone();
    let drop_playback = playback.clone();
    let (timer, file_drop) = platform::batched_file_drops(
        move |window| {
            drop_app
                .upgrade()
                .map_or(Ok(playlist_drop::Target::Player(None)), |app| {
                    playlist_drop::target(&app, window, &drop_playback)
                })
        },
        move |target, paths| {
            if let Some(app) = weak_app.upgrade() {
                playlist_drop::handle(&app, &timer_player, target, paths);
            }
        },
    );
    let focused = Rc::new(platform::PlayerFocus::new(
        app.window()
            .with_winit_window(|window| window.has_focus())
            .unwrap_or(false),
    ));
    let event_player = player;
    let event_playback = playback;
    let event_app = app.as_weak();
    let event_focused = Rc::downgrade(&focused);
    let playlist_hover = Rc::new(PlaylistHover::new(app));
    let native_drop = playlist_drop::register_desktop(
        app,
        &event_player,
        event_playback.clone(),
        playlist_hover.clone(),
    );
    native_drop.attach_owner(native_host.clone());
    #[cfg(target_os = "macos")]
    native_drop.set_first_click_player(app);
    let mut script_keys = embedded_input::WindowKeys::default();
    app.window().on_winit_window_event(move |window, event| {
        native_drop.attach(window);
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        if super::playlist_drag_export::window_event(&event_app, window, event) {
            return EventResult::PreventDefault;
        }
        controller::observe(&event_app, native_host.as_ref(), window, event);
        if scroll_input.window_event(window, event) {
            return EventResult::PreventDefault;
        }
        platform::update_sidebar_window_focus(&event_app, event);
        // The native event arrives before Slint can match a menu accelerator.
        if script_keys.handle(&event_app, event) {
            return EventResult::PreventDefault;
        }
        if let winit::event::WindowEvent::Ime(winit::event::Ime::Commit(text)) = event
            && let Some(app) = event_app.upgrade()
            && super::playlist_actions::commit_type_selection(&app, text)
        {
            return EventResult::PreventDefault;
        }
        if matches!(event, winit::event::WindowEvent::ScaleFactorChanged { .. })
            && let Some(app) = event_app.upgrade()
        {
            super::playlist_actions::refresh_type_selection_ime(&app);
        }
        if handle_window_event(window, event) == EventResult::PreventDefault {
            return EventResult::PreventDefault;
        }
        if matches!(event, winit::event::WindowEvent::CursorMoved { .. })
            && let Some(app) = event_app.upgrade()
        {
            platform::track_plugin_pointer(&app, window, event);
        }
        file_drop(window, event);
        // The target of the first file is captured before the temporary sidebar closes.
        playlist_hover.on_event(event);
        if let winit::event::WindowEvent::Focused(now_focused) = event
            && let Some(focused) = event_focused.upgrade()
        {
            focused.update(*now_focused);
            if *now_focused && let Some(app) = event_app.upgrade() {
                app.invoke_player_activated();
            }
        }
        EventResult::Propagate
    });
    (
        timer,
        PlayerWindowFocusRegistration {
            _focused: focused,
            registry_id,
        },
    )
}

pub(super) fn open_player_windows() -> Vec<PlayerWindow> {
    PLAYER_WINDOWS.with(|registered| {
        let mut registered = registered.borrow_mut();
        registered.retain(|(_, weak)| weak.upgrade().is_some());
        registered
            .iter()
            .filter_map(|(_, weak)| weak.upgrade())
            .collect()
    })
}

pub(super) struct InstalledInput {
    pub(super) file_drop_timer: Rc<slint::Timer>,
    pub(super) player_window_focus: PlayerWindowFocusRegistration,
    pub(super) scroll_monitor: platform::PlayerScrollMonitor,
    pub(super) seek_gestures: Rc<SeekGestures>,
}

pub(super) fn install(
    app: &PlayerWindow,
    player: &riina_mpv::CommandSender,
    latest_playback: crate::PlaybackStore,
    resize_filter: Option<crate::window_aspect::WindowEventFilter>,
    fullscreen: Rc<super::fullscreen::Controller>,
    native_host: Option<slint::Weak<crate::NativeVideoHost>>,
    plugin_pointer: Option<super::plugins::PointerInput>,
) -> InstalledInput {
    let (scroll_input, scroll_monitor) = scroll::install(app, player, latest_playback.clone());
    let seek_gestures = scroll_input.seek.clone();
    let clicks = mouse::install(app, player, latest_playback.clone());
    mouse::install_window_drag(app, native_host.clone());
    let mut gestures = platform::player_gesture_handler(app, player, mouse::dispatch);
    let probe_fullscreen = super::fullscreen::probe_after_window_event(fullscreen);
    // Slint has one Winit callback per window. Keep native gestures and size
    // constraints on the same route as file drops, wheel input and focus.
    let (file_drop_timer, player_window_focus) = install_window_events(
        app,
        player.clone(),
        latest_playback.clone(),
        scroll_input,
        native_host,
        move |window, event| {
            if let Some(pointer) = &plugin_pointer {
                pointer.observe(window, event);
            }
            clicks.observe(event);
            probe_fullscreen(event);
            gestures(event);
            resize_filter
                .as_ref()
                .map_or(EventResult::Propagate, |resize| resize(window, event))
        },
    );
    InstalledInput {
        file_drop_timer,
        player_window_focus,
        scroll_monitor,
        seek_gestures,
    }
}
pub(super) fn install_mpv_input_action(app: &PlayerWindow, context: &super::PlayerContext) {
    use super::bind;
    bind!(
        context,
        app.global::<riina_ui::PlayerControlActions>(),
        on_execute_mpv_input_action,
        |ctx, action| {
            let Some(app) = ctx.app() else { return };
            if action.trim() == "stop" {
                app.global::<PlayerMenuActions>().invoke_stop();
                return;
            }
            app.global::<riina_ui::PlayerControlActions>()
                .invoke_activity();
            ctx.send(Command::MpvInputAction(action.to_string()));
        }
    );
}
