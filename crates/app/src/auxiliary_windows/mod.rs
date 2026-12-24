pub(crate) mod about_window;
pub(crate) mod appearance;
mod auxiliary_frame;
pub(crate) mod close_observer;
pub(crate) mod crop_editor;
pub(crate) mod font_picker;
pub(crate) mod frame_autosave;
pub(crate) mod log_viewer;
pub(crate) mod media_inspector;
pub(crate) mod media_open_error;
pub(crate) mod open_url;
pub(crate) mod playback_history_window;
pub(crate) mod release_highlights;
mod reuse;
pub(crate) mod video_filter_window;
pub(crate) mod visible_refresh;
mod window_error;

#[cfg(test)]
pub(crate) use reuse::exercise_release;
pub(crate) use reuse::{release_closed, reuse_or_create};
pub(crate) use window_error::WindowError;
