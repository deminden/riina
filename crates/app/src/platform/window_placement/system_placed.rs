//! Placement where the window system, not the player, positions windows.

/// The window system places new windows here before it shows them.
pub(crate) fn conceal_until_placed<W: slint::ComponentHandle>(_window: &W) -> impl Sized + use<W> {}

/// Only Windows presents a player in a separate native host.
pub(crate) fn conceal_until_sized(_host: &crate::NativeVideoHost, _app: &crate::PlayerWindow) {}

/// Auxiliary windows keep the position the window system gives them here.
pub(crate) fn center_auxiliary_window(
    _window: &(impl slint::ComponentHandle + 'static),
    _owner: &(impl slint::ComponentHandle + 'static),
) {
}

/// Place a new player on the remembered display when it is still connected.
pub(crate) fn center_player_window(window: &(impl slint::ComponentHandle + 'static)) {
    crate::platform::player_screen::prefer_saved_display(window);
}

/// Monitor work areas are not read on this platform.
pub(crate) fn window_work_area(
    _window: &slint::Window,
) -> Option<riina_core::window_resize::ScreenRect> {
    None
}

/// No embedded native video surface exists on this platform.
pub(crate) fn native_video_surface_signature(_window: &slint::Window) -> Option<u64> {
    None
}
