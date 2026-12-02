//! Integrate Music Mode commands and compact window sizing with the player.
use crate::{PlayerWindow, music_mode_layout};
use slint::ComponentHandle;
use std::cell::Cell;

pub(super) fn install_window_resize(app: &PlayerWindow) {
    let resize_owner = app.as_weak();
    app.on_music_mode_resize_finished(move || {
        if let Some(app) = resize_owner.upgrade() {
            music_mode_layout::finish_resize(&app, app.window());
        }
    });
    let saved_frame = Cell::new(None::<music_mode_layout::MainWindowFrame>);
    let compact_base_height = Cell::new(None);
    #[cfg(target_os = "linux")]
    let display_height = crate::platform::window_sizing::DisplayHeightWatch::default();
    let weak = app.as_weak();
    app.on_music_mode_changed(move || {
        let Some(app) = weak.upgrade() else { return };
        let window = app.window();
        if app
            .global::<riina_ui::PlayerMusicModeState>()
            .get_music_mode()
        {
            if saved_frame.get().is_none() {
                saved_frame.set(Some(music_mode_layout::MainWindowFrame::leave(window)));
            }
            music_mode_layout::apply_compact_size(&app, window, None, &compact_base_height);
            #[cfg(target_os = "linux")]
            display_height.update(&app);
            return;
        }
        #[cfg(target_os = "linux")]
        display_height.stop();
        compact_base_height.set(None);
        if let Some(frame) = saved_frame.take() {
            frame.restore(window, None);
        }
        app.invoke_main_window_restored();
    });
}
