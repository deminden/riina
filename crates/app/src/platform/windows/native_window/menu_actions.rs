//! Menu callbacks retain only weak UI handles; UiSession remains the engine owner.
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

pub(super) fn install(host: &NativeVideoHost, app: &PlayerWindow) {
    install_application_actions(host, app);
    install_audio_actions(host, app);
    install_subtitle_actions(host, app);
    install_video_window_actions(host, app);
}

fn install_application_actions(host: &NativeVideoHost, app: &PlayerWindow) {
    forward!(host, app, on_edit, |edit| {
        app.menu_actions().invoke_edit(edit);
    });
    forward!(host, app, on_create_welcome_window, || {
        app.menu_actions().invoke_create_welcome_window();
    });
    forward!(host, app, on_open_media_file, || {
        app.menu_actions().invoke_open_file();
    });
    forward!(host, app, on_open_file_alternative, || {
        app.menu_actions().invoke_open_file_alternative();
    });
    forward!(host, app, on_open_folder, || {
        app.menu_actions().invoke_open_folder();
    });
    forward!(host, app, on_reveal_current_media, || {
        app.menu_actions().invoke_reveal_current_media();
    });
    forward!(host, app, on_delete_current_media, || {
        app.menu_actions().invoke_delete_current_media();
    });
    forward!(host, app, on_show_playback_history, || {
        app.menu_actions().invoke_show_playback_history();
    });
    forward!(host, app, on_show_log_viewer, || {
        app.menu_actions().invoke_show_log_viewer();
    });
    forward!(host, app, on_show_inspector, || {
        app.menu_actions().invoke_show_inspector();
    });
    forward!(host, app, on_show_release_highlights, || {
        app.menu_actions().invoke_show_release_highlights();
    });
    forward!(host, app, on_save_current_playlist, || {
        app.menu_actions().invoke_save_current_playlist();
    });
    forward!(host, app, on_save_downloaded_subtitle, || {
        app.menu_actions().invoke_save_downloaded_subtitle();
    });
    forward!(host, app, on_show_about, || {
        app.menu_actions().invoke_show_about();
    });
    forward!(host, app, on_check_for_updates, || {
        app.menu_actions().invoke_check_for_updates();
    });
    let menu_app = app.as_weak();
    host.on_open_help_link(move |destination| {
        let Some(app) = menu_app.upgrade() else {
            return;
        };
        let Some(url) = crate::player_ui::help_menu_url(destination.as_str()) else {
            return;
        };
        if let Err(error) = crate::platform::open_http_url_in_browser(url) {
            crate::diagnostics::report(&app, format!("Could not open the Help link: {error}"));
        }
    });
    forward!(host, app, on_dump_debug_info, || {
        app.menu_actions().invoke_dump_debug_info();
    });
    forward!(host, app, on_quit_riina, || {
        app.menu_actions().invoke_quit_riina();
    });
    let menu_host = host.as_weak();
    forward!(host, app, on_hide_riina, || {
        app.menu_actions().invoke_hide_riina();
    });
    host.on_minimize_window(move || {
        if let Some(host) = menu_host.upgrade() {
            crate::platform::minimize_window(host.window());
        }
    });
    let menu_host = host.as_weak();
    host.on_zoom_window(move || {
        if let Some(host) = menu_host.upgrade() {
            crate::platform::toggle_zoom_window(host.window());
        }
    });
    let menu_host = host.as_weak();
    host.on_bring_all_to_front(move || {
        if let Some(host) = menu_host.upgrade()
            && let Err(error) =
                super::super::bring_to_front::bring_all_riina_windows_to_front(host.window())
        {
            crate::diagnostics::warn!("Could not bring all Riina windows forward: {error}");
        }
    });
    forward!(host, app, on_select_player_window, |token| {
        app.menu_actions().invoke_select_player_window(token);
    });
    forward!(host, app, on_close_player, || {
        app.menu_actions().invoke_close_player();
    });
    forward!(host, app, on_open_url_dialog, || {
        app.menu_actions().invoke_open_url_dialog();
    });
    forward!(host, app, on_open_url_alternative, || {
        app.menu_actions().invoke_open_url_alternative();
    });
    forward!(host, app, on_open_recent_path, |path| {
        app.menu_actions().invoke_open_recent_path(path);
    });
    forward!(host, app, on_clear_open_recent, || {
        app.menu_actions().invoke_clear_open_recent();
    });
    forward!(host, app, on_toggle_music_mode, || {
        app.menu_actions().invoke_toggle_music_mode();
    });
    forward!(host, app, on_toggle_video_reflection, |horizontal| {
        app.menu_actions()
            .invoke_toggle_video_reflection(horizontal);
    });
    forward!(host, app, on_select_menu_playlist_item, |token| {
        app.menu_actions().invoke_playlist_action(12, token);
    });
    forward!(host, app, on_select_menu_chapter_item, |token| {
        app.menu_actions().invoke_select_chapter_menu(token);
    });
    forward!(host, app, on_show_video_panel, || {
        app.menu_actions().invoke_toggle_settings_pane(6);
    });
    forward!(host, app, on_show_plugins_panel, || {
        app.menu_actions().invoke_toggle_plugins_pane();
    });
}

fn install_audio_actions(host: &NativeVideoHost, app: &PlayerWindow) {
    forward!(host, app, on_cycle_audio_tracks, || {
        app.menu_actions().invoke_cycle_audio_track();
    });
    forward!(host, app, on_select_menu_audio_track, |token| {
        app.menu_actions()
            .invoke_select_item(CatalogSelection::AudioTrack, token);
    });
    forward!(host, app, on_load_external_audio, || {
        app.menu_actions().invoke_browse_files(1);
    });
    forward!(host, app, on_select_audio_device, |device| {
        app.menu_actions().invoke_set_audio_device(device);
    });
    forward!(host, app, on_adjust_volume, |delta| {
        app.menu_actions().invoke_adjust_volume(delta);
    });
    forward!(host, app, on_toggle_mute, || {
        app.menu_actions().invoke_toggle_mute();
    });
    forward!(host, app, on_show_audio_panel, || {
        app.menu_actions().invoke_toggle_settings_pane(1);
    });
    forward!(host, app, on_adjust_audio_delay, |delta| {
        app.menu_actions().invoke_adjust_audio_delay(delta);
    });
    forward!(host, app, on_reset_audio_delay, || {
        app.menu_actions().invoke_reset_audio_delay();
    });
}

fn install_subtitle_actions(host: &NativeVideoHost, app: &PlayerWindow) {
    forward!(host, app, on_cycle_subtitles, || {
        app.menu_actions().invoke_cycle_subtitle_track();
    });
    forward!(host, app, on_toggle_subtitle_visibility, || {
        app.menu_actions().invoke_toggle_subtitle_visibility();
    });
    forward!(host, app, on_show_subtitles_panel, || {
        app.menu_actions().invoke_toggle_settings_pane(2);
    });
    forward!(host, app, on_select_subtitle_track, |token| {
        app.menu_actions()
            .invoke_select_item(CatalogSelection::PrimarySubtitle, token);
    });
    forward!(host, app, on_select_secondary_subtitle, |token| {
        app.menu_actions()
            .invoke_select_item(CatalogSelection::SecondarySubtitle, token);
    });
    forward!(host, app, on_toggle_secondary_subtitle_visibility, || {
        app.menu_actions()
            .invoke_toggle_secondary_subtitle_visibility();
    });
    forward!(host, app, on_load_external_subtitle, || {
        app.menu_actions().invoke_browse_files(2);
    });
    forward!(host, app, on_find_online_subtitles, || {
        app.menu_actions().invoke_find_online_subtitles();
    });
    forward!(host, app, on_find_online_subtitles_with_provider, |index| {
        app.menu_actions()
            .invoke_find_online_subtitles_with_provider(index);
    });
    forward!(host, app, on_find_online_subtitles_with_plugin, |key| {
        app.menu_actions()
            .invoke_find_online_subtitles_with_plugin(key);
    });
    forward!(host, app, on_set_subtitle_encoding, |encoding| {
        app.menu_actions().invoke_set_subtitle_encoding(encoding);
    });
    forward!(host, app, on_multiply_subtitle_scale, |factor| {
        app.menu_actions().invoke_multiply_subtitle_scale(factor);
    });
    forward!(host, app, on_reset_subtitle_scale, || {
        app.menu_actions().invoke_set_subtitle_scale_slider(0.0);
    });
    forward!(host, app, on_adjust_subtitle_delay, |delta| {
        app.menu_actions().invoke_adjust_subtitle_delay(delta);
    });
    forward!(host, app, on_reset_subtitle_delay, || {
        app.menu_actions().invoke_reset_subtitle_delay();
    });
    forward!(host, app, on_choose_subtitle_font, || {
        app.menu_actions().invoke_choose_subtitle_font();
    });
}

fn install_video_window_actions(host: &NativeVideoHost, app: &PlayerWindow) {
    forward!(host, app, on_cycle_video_track, || {
        app.menu_actions().invoke_cycle_video_track();
    });
    forward!(host, app, on_select_video_track, |token| {
        app.menu_actions()
            .invoke_select_item(CatalogSelection::VideoTrack, token);
    });
    forward!(host, app, on_fit_window_to_video, || {
        app.invoke_fit_window_to_video();
    });
    forward!(host, app, on_resize_window_command, |command| {
        app.menu_actions().invoke_resize_window_command(command);
    });
    forward!(host, app, on_toggle_fullscreen, || {
        app.menu_actions().invoke_toggle_fullscreen();
    });
    forward!(host, app, on_toggle_float_on_top, || {
        crate::player::window_level::request(&app, None);
    });
    forward!(host, app, on_toggle_window_aspect_lock, || {
        let layout = app.layout_state();
        if layout.get_edge_to_edge_video() && !app.crop_state().get_crop_editing() {
            layout.set_unlock_window_aspect_ratio(!layout.get_unlock_window_aspect_ratio());
        }
    });
    forward!(host, app, on_toggle_live_text, || {
        app.menu_actions().invoke_toggle_live_text();
    });
}

pub(super) fn install_playback(host: &NativeVideoHost, app: &PlayerWindow) {
    forward!(host, app, on_set_menu_video_crop, |index| {
        app.menu_actions().invoke_set_menu_video_crop(index);
    });
    forward!(host, app, on_toggle_delogo, || {
        app.menu_actions().invoke_toggle_delogo();
    });
    forward!(host, app, on_toggle_saved_video_filter, |filter, name| {
        app.menu_actions()
            .invoke_toggle_saved_video_filter(filter, name);
    });
    forward!(host, app, on_open_video_filters, || {
        app.menu_actions().invoke_open_video_filters();
    });
    forward!(host, app, on_toggle_saved_audio_filter, |filter, name| {
        app.menu_actions()
            .invoke_toggle_saved_audio_filter(filter, name);
    });
    forward!(host, app, on_open_audio_filters, || {
        app.menu_actions().invoke_open_audio_filters();
    });
    forward!(host, app, on_set_menu_video_rotation, |degrees| {
        app.menu_actions().invoke_set_menu_video_rotation(degrees);
    });
    forward!(host, app, on_set_menu_video_aspect, |index| {
        app.menu_actions().invoke_set_menu_video_aspect(index);
    });
    forward!(host, app, on_toggle_deinterlace, || {
        app.menu_actions().invoke_toggle_deinterlace();
    });
    forward!(host, app, on_take_screenshot, || {
        app.menu_actions().invoke_take_screenshot();
    });
    forward!(host, app, on_open_screenshot_folder, || {
        app.menu_actions().invoke_open_screenshot_folder();
    });
    forward!(host, app, on_open_preferences, || {
        app.menu_actions().invoke_open_preferences();
    });
    let plugin_manager_app = app.as_weak();
    host.on_manage_plugins(move || {
        if let Some(app) = plugin_manager_app.upgrade() {
            app.set_preferences_target_pane(9);
            app.menu_actions().invoke_open_preferences();
        }
    });
    forward!(host, app, on_reload_plugins, || {
        app.menu_actions().invoke_reload_plugins();
    });
    forward!(host, app, on_activate_plugin_menu_item, |token| {
        app.menu_actions().invoke_activate_plugin_menu_item(token);
    });
    forward!(host, app, on_open_plugin_developer_tool, |token| {
        app.menu_actions().invoke_open_plugin_developer_tool(token);
    });
    forward!(host, app, on_open_jump_time_dialog, || {
        app.menu_actions().invoke_open_jump_time_dialog();
    });
    forward!(host, app, on_toggle_pause, || {
        app.menu_actions().invoke_toggle_pause();
    });
    forward!(host, app, on_stop, || {
        app.menu_actions().invoke_stop();
    });
    forward!(host, app, on_seek_relative, |seconds| {
        app.menu_actions().invoke_seek_relative(seconds);
    });
    let player = app.as_weak();
    host.on_profile_menu_step(move |index| {
        player
            .upgrade()
            .is_some_and(|app| app.menu_actions().invoke_profile_menu_step(index))
    });
    forward!(host, app, on_seek, |seconds| {
        app.menu_actions().invoke_seek(seconds);
    });
    forward!(host, app, on_frame_step, || {
        app.menu_actions().invoke_frame_step();
    });
    forward!(host, app, on_frame_back_step, || {
        app.menu_actions().invoke_frame_back_step();
    });
    forward!(host, app, on_set_speed, |factor| {
        app.menu_actions().invoke_speed(factor);
    });
    forward!(host, app, on_reset_speed, || {
        app.menu_actions().invoke_reset_speed();
    });
    forward!(host, app, on_cycle_ab_loop, || {
        app.menu_actions().invoke_cycle_ab_loop();
    });
    forward!(host, app, on_toggle_file_loop, || {
        app.menu_actions().invoke_toggle_file_repeat();
    });
    forward!(host, app, on_toggle_playlist_loop, || {
        app.menu_actions().invoke_toggle_playlist_repeat();
    });
    forward!(host, app, on_playlist_next, || {
        app.menu_actions().invoke_playlist_next();
    });
    forward!(host, app, on_playlist_previous, || {
        app.menu_actions().invoke_playlist_previous();
    });
    forward!(host, app, on_show_playlist_panel, || {
        app.menu_actions().invoke_toggle_playlist_pane(4);
    });
    forward!(host, app, on_show_chapters_panel, || {
        app.menu_actions().invoke_toggle_playlist_pane(3);
    });
    forward!(host, app, on_adjust_chapter, |delta| {
        app.menu_actions().invoke_adjust_chapter(delta);
    });
}
