//! Native services are isolated here; core state and the shared UI own behavior.
pub(crate) mod about_versions;
mod error;
pub(crate) use error::PlatformError;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows", test))]
mod active_poll;
pub(crate) mod application_lifecycle;
pub(crate) mod application_settings;
pub(crate) mod auxiliary_dialogs;
pub(crate) mod browser_activation;
mod capabilities;
pub(crate) mod child_process;
pub(crate) use capabilities::capabilities;
pub(crate) mod clipboard;
pub(crate) mod crash_reports;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(crate) mod desktop_drop;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod desktop_recent;
pub(crate) mod display_blackout;
pub(crate) mod file_associations;
pub(crate) mod file_move;
mod file_reveal;
#[cfg(any(windows, target_os = "macos"))]
pub(crate) mod font_picker_window;
pub(crate) mod fullscreen_window;
// The shared smoke protocol, driven by the Windows native window and the
// Linux shared-GL player.
#[cfg(any(target_os = "windows", target_os = "linux"))]
mod gui_smoke;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod inactive_playback;
#[cfg(target_os = "linux")]
mod x11_selection;
#[cfg(target_os = "linux")]
pub(crate) use unix::visibility::is_wayland_window;
pub(crate) mod key_presets;
pub(crate) mod language;
mod pip_session;
pub(crate) mod plugin_application;
pub(crate) mod plugin_dialogs;
pub(crate) use pip_session::PictureInPictureSession;
pub(crate) mod playback_power;
mod player_input;
pub(crate) mod player_thumbnails;
pub(crate) mod player_touch_bar;
pub(crate) mod playlist_drag_export;
pub(crate) mod playlist_menu;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
mod plugin_overlay;
mod plugin_page;
#[cfg(target_os = "macos")]
pub(crate) use player_input::native_key_position;
pub(crate) use player_input::{
    NativeMouseEvent, NativeScrollEvent, PlayerFocus, PlayerScrollMonitor, WinitWheelInput,
    batched_file_drops, bind_controller_alignment_feedback, bind_controller_arrow_pressure,
    cursor_in_client, file_drop_position, native_mouse_details, player_gesture_handler,
    winit_wheel_input,
};
mod plugin_presentation;
pub(crate) use plugin_presentation::{
    PluginMenuObservation, PluginOverlayDelivery, PluginPresenters, pump_plugin_webviews,
};
mod plugin_resources;
pub(crate) mod plugin_settings;
pub(crate) mod plugin_standalone;
pub(crate) mod plugin_text_encoding;
pub(crate) mod plugin_window;
pub(crate) mod preferences;
pub(crate) mod settings_file;
mod shared_video;
pub(crate) mod startup;
pub(crate) mod startup_input;
pub(crate) mod subtitle_color_panel;
pub(crate) mod text_edit;
pub(crate) mod text_recognition;
pub(crate) mod update_installer;
pub(crate) use shared_video::SharedVideoExtras;
pub(crate) mod player_screen;
pub(crate) mod system_media_session;
pub(crate) mod window_document;
pub(crate) mod window_level;
mod window_materials;
pub(crate) use window_materials::{SurfaceRole, apply_window_material};
mod appearance;
mod fatal_error;
mod file_paths;
mod recent_documents;
mod shell_open;
pub(crate) mod window_menu;
mod window_placement;
#[cfg(not(target_os = "macos"))]
pub(crate) use appearance::system_font_family_name;
#[cfg(any(target_os = "windows", test))]
pub(crate) use appearance::update_display_color;
pub(crate) use appearance::{
    configure_player_appearance, surface_material_title, system_reduce_motion_enabled,
};
#[cfg(target_os = "linux")]
pub(crate) use appearance::{desktop_dark_preference, refresh_desktop_materials};
#[cfg(target_os = "windows")]
pub(crate) use appearance::{windows_accent_color, windows_accent_foreground};
pub(crate) use fatal_error::show_fatal_error;
pub(crate) use file_paths::{is_remote_volume, resolve_alias_path};
#[cfg(target_os = "macos")]
pub(crate) use recent_documents::native_recent_documents;
pub(crate) use recent_documents::{
    clear_recent_documents, finish_recent_document_clears, initialize_recent_documents,
    remember_recent_documents,
};
pub use shell_open::{
    is_http_url, open_directory, open_http_url_in_browser, reveal_file, screenshot_directory,
};
pub(crate) use shell_open::{
    open_associated_path, open_plugin_contact_email, open_screenshot_directory, plugin_email_link,
    reveal_files, system_trash_name,
};
pub(crate) use system_media_session::SystemMediaSession;
pub(crate) use window_placement::{
    center_auxiliary_window, center_player_window, center_player_window_for_owner,
    conceal_until_placed, conceal_until_sized, hide_application, minimize_window,
    native_video_surface_signature, set_native_video_host_visible, show_window, toggle_zoom_window,
    track_plugin_pointer, window_work_area,
};
#[cfg(target_os = "windows")]
pub(crate) use window_placement::{player_window_center, settings_has_native_keyboard_focus};
pub(crate) mod video_adapter;
pub(crate) mod video_materials;
#[cfg(target_os = "linux")]
pub(crate) mod wayland_drop;
#[cfg(target_os = "linux")]
mod wayland_text_input;
#[cfg(target_os = "linux")]
pub(crate) use wayland_text_input::set_catalog_ime;
#[cfg(target_os = "linux")]
pub(crate) type CatalogImeCommit = dyn Fn(&str);
pub(crate) mod window_sizing;

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
mod plugin_sidebar;
#[cfg(target_os = "linux")]
pub(crate) use plugin_sidebar::update_sidebar_window_focus;
#[cfg(not(target_os = "linux"))]
pub(crate) fn update_sidebar_window_focus(
    _: &slint::Weak<crate::PlayerWindow>,
    _: &slint::winit_030::winit::event::WindowEvent,
) {
}
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "macos")]
pub(crate) use macos::SessionExtras;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub(crate) use plugin_sidebar::PluginSidebarPresenter;
#[cfg(target_os = "linux")]
pub(crate) use plugin_sidebar::pump_linux_webview_events;
#[cfg(target_os = "windows")]
pub(crate) use windows::file_drop::PlaylistDrag;
#[cfg(all(test, target_os = "windows"))]
pub(crate) use windows::file_drop::exercise_playlist_drop_callbacks;
#[cfg(target_os = "windows")]
pub(crate) use windows::materials::native_materials_enabled;
#[cfg(not(target_os = "macos"))]
mod session_extras;
#[cfg(not(target_os = "macos"))]
pub(crate) use session_extras::SessionExtras;
#[cfg(target_os = "windows")]
pub(crate) use windows::{
    NativePresentation, NativeVideoMaterialCapture, file_dialog, own_alert, save_file_dialog,
    select_files, services::*, window_sizing::WindowSizing,
};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::file_panel::choose_media as choose_application_media;
#[cfg(target_os = "macos")]
pub(crate) use macos::{
    ControlGesture, GesturePhase, MacPictureInPicture, MacPluginMenuObserver, RemoteMediaAction,
    SystemMediaControls, control_gesture, display_identity, icc_profile_for_window,
};
#[cfg(target_os = "macos")]
use macos::{MediaEvent, SystemActivity};

/// macOS alerts are application modal and always open in front.
#[cfg(target_os = "macos")]
pub(crate) fn own_alert(alert: rfd::AsyncMessageDialog) -> rfd::AsyncMessageDialog {
    alert
}

#[cfg(target_os = "macos")]
pub(crate) use macos::system_font_family_name;

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod unix;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) use unix::{NativePresentation, save_file_dialog, select_files, services::*};
