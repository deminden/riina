// Declared first: the section modules below use its `preference_fields!` macro.
#[macro_use]
pub(crate) mod section_fields;

pub(crate) mod advanced_preferences;
pub(crate) mod appearance_preferences;
pub(crate) mod audio_preferences;
pub(crate) mod codec_preferences;
pub(crate) mod control_preferences;
pub(crate) mod key_binding_preferences;
pub(crate) mod key_binding_profiles;
pub(crate) mod language_token_preferences;
pub(crate) mod layout_preferences;
pub(crate) mod liquid_glass_preferences;
pub(crate) mod model;
pub(crate) mod network_cache_edit;
pub(crate) mod network_cache_preferences;
pub(crate) mod network_connection_preferences;
pub(crate) mod network_ytdl_preferences;
pub(crate) mod online_subtitles_preferences;
pub(crate) mod osc_preferences;
pub(crate) mod osd_preferences;
pub(crate) mod pip_preferences;
pub(crate) mod plugin_preferences;
pub(crate) mod preference_load;
pub(crate) mod preference_store;
pub(crate) mod preferences_window;
pub(crate) mod screenshot_preferences;
pub(crate) mod sidebar_preferences;
pub(crate) mod subtitle_auto_load_preferences;
pub(crate) mod subtitle_other_preferences;
pub(crate) mod subtitle_position_preferences;
pub(crate) mod subtitle_preferences;
pub(crate) mod thumbnail_preferences;
pub(crate) mod tone_mapping_preferences;
pub(crate) mod utilities_preferences;
pub(crate) mod window_resize_preferences;

#[cfg(test)]
mod section_error_tests;

/// Keep trying the remaining rollback commands if the decoder rejects one.
fn restore_playback(sender: &riina_mpv::CommandSender, command: riina_core::Command) {
    if let Err(error) = sender.send(command) {
        crate::diagnostics::warn!("Could not restore a live playback preference: {error}");
    }
}
