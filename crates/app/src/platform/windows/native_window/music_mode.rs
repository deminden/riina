use super::{Slot, align};
use crate::{
    NativeVideoHost, PlayerWindow,
    music_mode_layout::{self, MainWindowFrame},
    platform::windows::menu_focus::MenuFocus,
    window_aspect::defer_window_update,
};
use riina_ui::PlayerMusicModeState;
use slint::ComponentHandle;
use std::{cell::Cell, rc::Rc};

pub(super) fn install(host: &NativeVideoHost, app: &PlayerWindow, menu: &Slot<MenuFocus>) {
    let resize_app = app.as_weak();
    let resize_host = host.as_weak();
    app.on_music_mode_resize_finished(move || {
        if let (Some(app), Some(host)) = (resize_app.upgrade(), resize_host.upgrade()) {
            music_mode_layout::finish_resize(&app, host.window());
        }
    });
    let saved_frame = Rc::new(Cell::new(None));
    let compact_base_height = Rc::new(Cell::new(None));
    let pending = Rc::new(Cell::new(false));
    let music_host = host.as_weak();
    let music_app = app.as_weak();
    let music_menu = menu.clone();
    app.on_music_mode_changed(move || {
        let Some(app) = music_app.upgrade() else {
            return;
        };
        let host = music_host.clone();
        let menu = music_menu.clone();
        let saved_frame = saved_frame.clone();
        let compact_base_height = compact_base_height.clone();
        defer_window_update(&app, &pending, move |app| {
            if let Some(host) = host.upgrade() {
                apply(&host, &app, &menu, &saved_frame, &compact_base_height);
            }
        });
    });
}

fn apply(
    host: &NativeVideoHost,
    app: &PlayerWindow,
    menu: &Slot<MenuFocus>,
    saved_frame: &Cell<Option<MainWindowFrame>>,
    compact_base_height: &Cell<Option<f64>>,
) {
    let window = host.window();
    let active = app.global::<PlayerMusicModeState>().get_music_mode();
    // Capture the main client before detaching the menu changes its height.
    let entering = (active && saved_frame.get().is_none()).then(|| MainWindowFrame::leave(window));
    let leaving = !active && saved_frame.get().is_some();
    if (entering.is_some() || leaving)
        && let Some(menu) = menu.borrow().as_ref()
        && let Err(error) = menu.set_visible(!active && !app.get_fullscreen())
    {
        if let Some(frame) = entering {
            frame.restore_placement(window);
        }
        app.set_status(error.into());
        return;
    }
    if active {
        if let Some(frame) = entering {
            saved_frame.set(Some(frame));
        }
        music_mode_layout::apply_compact_size(app, window, Some(app.window()), compact_base_height);
        align(window, app);
    } else {
        compact_base_height.set(None);
        if let Some(frame) = saved_frame.take() {
            frame.restore(window, Some(app.window()));
            align(window, app);
        }
        app.invoke_main_window_restored();
    }
}
