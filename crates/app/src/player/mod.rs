pub(crate) mod auto_playlist;
pub mod automatic_music_mode;
pub(crate) mod fullscreen_info;
pub(crate) mod media_open;
pub(crate) mod music_mode_layout;
pub(crate) mod opening_fullscreen;
pub(crate) mod player_manager;
pub(crate) mod player_ui;
pub(crate) mod playlist_edits;
pub(crate) mod playlist_export;
pub(crate) mod playlist_metadata;
pub(crate) mod presentation;
pub(crate) mod screenshot_osd;
pub(crate) mod screenshot_output;
pub(crate) mod seek_osd;
pub(crate) mod surface;
pub(crate) mod thumbnail_cache;
pub(crate) mod thumbnail_preview;
pub(crate) mod transition_frame;
pub(crate) mod video_blur;
pub(crate) mod video_osd;
pub(crate) mod window_aspect;
pub(crate) mod window_controls;
pub(crate) mod window_level;

/// Whether the crop editor or a dialog owns the player's input.
pub(crate) fn is_editing_or_asking(app: &crate::PlayerWindow) -> bool {
    app.crop_state().get_crop_editing() || app.dialog_state().get_dialog_open()
}
