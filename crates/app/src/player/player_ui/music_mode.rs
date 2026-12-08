//! Integrate Music Mode commands and compact window sizing with the player.
use crate::ui_binding::bind;
use crate::{PlayerWindow, music_mode_layout};
use slint::ComponentHandle;
use std::cell::Cell;

pub(super) fn install_window_resize(app: &PlayerWindow) {
    bind!(window(app), app, on_music_mode_resize_finished, [], |app| {
        music_mode_layout::finish_resize(&app, app.window());
    });
    let saved_frame = Cell::new(None::<music_mode_layout::MainWindowFrame>);
    let compact_base_height = Cell::new(None);
    #[cfg(target_os = "linux")]
    let work_area = crate::platform::window_sizing::WorkAreaWatch::default();
    bind!(window(app), app, on_music_mode_changed, [], |app| {
        let window = app.window();
        if app.music_mode_state().get_music_mode() {
            if saved_frame.get().is_none() {
                saved_frame.set(Some(music_mode_layout::MainWindowFrame::leave(window)));
            }
            music_mode_layout::apply_compact_size(&app, window, None, &compact_base_height);
            #[cfg(target_os = "linux")]
            work_area.update(&app);
            return;
        }
        #[cfg(target_os = "linux")]
        work_area.stop();
        compact_base_height.set(None);
        if let Some(frame) = saved_frame.take() {
            frame.restore(window, None);
        }
        app.invoke_main_window_restored();
    });
}
