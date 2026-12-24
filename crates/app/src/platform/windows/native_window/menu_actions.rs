//! Menu callbacks retain only weak UI handles; UiSession remains the engine owner.
use crate::ui_binding::bind;
use crate::{CatalogSelection, NativeVideoHost, PlayerWindow};
use slint::ComponentHandle;

macro_rules! forward {
    ($host:expr, $app:ident, $callback:ident, || $body:block) => {
        forward!($host, $app, $callback, | | $body);
    };
    ($host:expr, $app:ident, $callback:ident, |$($arg:ident),*| $body:block) => {
        let weak = $app.as_weak();
        $host.$callback(move |$($arg),*| {
            if let Some($app) = weak.upgrade() {
                $body
            }
        });
    };
}

/// Forward host menu callbacks to the player's menu actions.
macro_rules! forward_menu {
    ($host:expr, $app:ident, $($callback:ident($($arg:ident),*) => $action:ident($($value:expr),*)),+ $(,)?) => {
        $(forward!($host, $app, $callback, |$($arg),*| {
            $app.menu_actions().$action($($value),*);
        });)+
    };
}

pub(super) fn install(host: &NativeVideoHost, app: &PlayerWindow) {
    install_application_actions(host, app);
    install_audio_actions(host, app);
    install_subtitle_actions(host, app);
    install_video_window_actions(host, app);
}

fn install_application_actions(host: &NativeVideoHost, app: &PlayerWindow) {
    forward_menu!(
        host,
        app,
        on_edit(edit) => invoke_edit(edit),
        on_create_welcome_window() => invoke_create_welcome_window(),
        on_open_media_file() => invoke_open_file(),
        on_open_file_alternative() => invoke_open_file_alternative(),
        on_open_folder() => invoke_open_folder(),
        on_reveal_current_media() => invoke_reveal_current_media(),
        on_delete_current_media() => invoke_delete_current_media(),
        on_show_playback_history() => invoke_show_playback_history(),
        on_show_log_viewer() => invoke_show_log_viewer(),
        on_show_inspector() => invoke_show_inspector(),
        on_show_release_highlights() => invoke_show_release_highlights(),
        on_save_current_playlist() => invoke_save_current_playlist(),
        on_save_downloaded_subtitle() => invoke_save_downloaded_subtitle(),
        on_show_about() => invoke_show_about(),
        on_check_for_updates() => invoke_check_for_updates(),
        on_open_help_link(destination) => invoke_open_help_link(destination),
        on_dump_debug_info() => invoke_dump_debug_info(),
        on_quit_riina() => invoke_quit_riina(),
        on_hide_riina() => invoke_hide_riina(),
    );
    bind!(window(host), host, on_minimize_window, [], |host| {
        crate::platform::minimize_window(host.window());
    });
    bind!(window(host), host, on_zoom_window, [], |host| {
        crate::platform::toggle_zoom_window(host.window());
    });
    bind!(window(host), host, on_bring_all_to_front, [], |host| {
        if let Err(error) =
            super::super::bring_to_front::bring_all_riina_windows_to_front(host.window())
        {
            crate::diagnostics::warn!("Could not bring all Riina windows forward: {error}");
        }
    });
    forward_menu!(
        host,
        app,
        on_select_player_window(token) => invoke_select_player_window(token),
        on_close_player() => invoke_close_player(),
        on_open_url_dialog() => invoke_open_url_dialog(),
        on_open_url_alternative() => invoke_open_url_alternative(),
        on_open_recent_path(path) => invoke_open_recent_path(path),
        on_clear_open_recent() => invoke_clear_open_recent(),
        on_toggle_music_mode() => invoke_toggle_music_mode(),
        on_toggle_video_reflection(horizontal) => invoke_toggle_video_reflection(horizontal),
        on_select_menu_playlist_item(token) => invoke_playlist_action(12, token),
        on_select_menu_chapter_item(token) => invoke_select_chapter_menu(token),
        on_show_video_panel() => invoke_toggle_settings_pane(6),
        on_show_plugins_panel() => invoke_toggle_plugins_pane(),
    );
}

fn install_audio_actions(host: &NativeVideoHost, app: &PlayerWindow) {
    forward_menu!(
        host,
        app,
        on_cycle_audio_tracks() => invoke_cycle_audio_track(),
        on_select_menu_audio_track(token) => invoke_select_item(CatalogSelection::AudioTrack, token),
        on_load_external_audio() => invoke_browse_files(1),
        on_select_audio_device(device) => invoke_set_audio_device(device),
        on_adjust_volume(delta) => invoke_adjust_volume(delta),
        on_toggle_mute() => invoke_toggle_mute(),
        on_show_audio_panel() => invoke_toggle_settings_pane(1),
        on_adjust_audio_delay(delta) => invoke_adjust_audio_delay(delta),
        on_reset_audio_delay() => invoke_reset_audio_delay(),
    );
}

fn install_subtitle_actions(host: &NativeVideoHost, app: &PlayerWindow) {
    forward_menu!(
        host,
        app,
        on_cycle_subtitles() => invoke_cycle_subtitle_track(),
        on_toggle_subtitle_visibility() => invoke_toggle_subtitle_visibility(),
        on_show_subtitles_panel() => invoke_toggle_settings_pane(2),
        on_select_subtitle_track(token) => invoke_select_item(CatalogSelection::PrimarySubtitle, token),
        on_select_secondary_subtitle(token) => invoke_select_item(CatalogSelection::SecondarySubtitle, token),
        on_toggle_secondary_subtitle_visibility() => invoke_toggle_secondary_subtitle_visibility(),
        on_load_external_subtitle() => invoke_browse_files(2),
        on_find_online_subtitles() => invoke_find_online_subtitles(),
        on_find_online_subtitles_with_provider(index) => invoke_find_online_subtitles_with_provider(index),
        on_find_online_subtitles_with_plugin(key) => invoke_find_online_subtitles_with_plugin(key),
        on_set_subtitle_encoding(encoding) => invoke_set_subtitle_encoding(encoding),
        on_step_subtitle_scale(larger) => invoke_step_subtitle_scale(larger),
        on_reset_subtitle_scale() => invoke_set_subtitle_scale_slider(0.0),
        on_adjust_subtitle_delay(delta) => invoke_adjust_subtitle_delay(delta),
        on_reset_subtitle_delay() => invoke_reset_subtitle_delay(),
        on_choose_subtitle_font() => invoke_choose_subtitle_font(),
    );
}

fn install_video_window_actions(host: &NativeVideoHost, app: &PlayerWindow) {
    forward_menu!(
        host,
        app,
        on_cycle_video_track() => invoke_cycle_video_track(),
        on_select_video_track(token) => invoke_select_item(CatalogSelection::VideoTrack, token),
    );
    forward!(host, app, on_fit_window_to_video, || {
        app.invoke_fit_window_to_video();
    });
    forward_menu!(
        host,
        app,
        on_resize_window_command(command) => invoke_resize_window_command(command),
        on_toggle_fullscreen() => invoke_toggle_fullscreen(),
    );
    forward!(host, app, on_toggle_float_on_top, || {
        crate::player::window_level::request(&app, None);
    });
    forward!(host, app, on_toggle_window_aspect_lock, || {
        let layout = app.layout_state();
        if layout.get_edge_to_edge_video() && !app.crop_state().get_crop_editing() {
            layout.set_unlock_window_aspect_ratio(!layout.get_unlock_window_aspect_ratio());
        }
    });
    forward_menu!(
        host,
        app,
        on_toggle_live_text() => invoke_toggle_live_text(),
    );
}

pub(super) fn install_playback(host: &NativeVideoHost, app: &PlayerWindow) {
    forward_menu!(
        host,
        app,
        on_set_menu_video_crop(index) => invoke_set_menu_video_crop(index),
        on_toggle_delogo() => invoke_toggle_delogo(),
        on_toggle_saved_video_filter(filter, name) => invoke_toggle_saved_video_filter(filter, name),
        on_open_video_filters() => invoke_open_video_filters(),
        on_toggle_saved_audio_filter(filter, name) => invoke_toggle_saved_audio_filter(filter, name),
        on_open_audio_filters() => invoke_open_audio_filters(),
        on_set_menu_video_rotation(degrees) => invoke_set_menu_video_rotation(degrees),
        on_set_menu_video_aspect(index) => invoke_set_menu_video_aspect(index),
        on_toggle_deinterlace() => invoke_toggle_deinterlace(),
        on_take_screenshot() => invoke_take_screenshot(),
        on_open_screenshot_folder() => invoke_open_screenshot_folder(),
        on_open_preferences() => invoke_open_preferences(),
    );
    bind!(window(app), host, on_manage_plugins, [], |app| {
        app.set_preferences_target_pane(9);
        app.menu_actions().invoke_open_preferences();
    });
    forward_menu!(
        host,
        app,
        on_reload_plugins() => invoke_reload_plugins(),
        on_activate_plugin_menu_item(token) => invoke_activate_plugin_menu_item(token),
        on_open_plugin_developer_tool(token) => invoke_open_plugin_developer_tool(token),
        on_open_jump_time_dialog() => invoke_open_jump_time_dialog(),
        on_toggle_pause() => invoke_toggle_pause(),
        on_stop() => invoke_stop(),
        on_seek_relative(seconds) => invoke_seek_relative(seconds),
    );
    bind!(
        window(app),
        host,
        on_profile_menu_step,
        [],
        |app, index| app.menu_actions().invoke_profile_menu_step(index),
        default(false)
    );
    forward_menu!(
        host,
        app,
        on_seek(seconds) => invoke_seek(seconds),
        on_frame_step() => invoke_frame_step(),
        on_frame_back_step() => invoke_frame_back_step(),
        on_set_speed(factor) => invoke_speed(factor),
        on_reset_speed() => invoke_reset_speed(),
        on_cycle_ab_loop() => invoke_cycle_ab_loop(),
        on_toggle_file_loop() => invoke_toggle_file_repeat(),
        on_toggle_playlist_loop() => invoke_toggle_playlist_repeat(),
        on_playlist_next() => invoke_playlist_next(),
        on_playlist_previous() => invoke_playlist_previous(),
        on_show_playlist_panel() => invoke_toggle_playlist_pane(4),
        on_show_chapters_panel() => invoke_toggle_playlist_pane(3),
        on_adjust_chapter(delta) => invoke_adjust_chapter(delta),
    );
}
