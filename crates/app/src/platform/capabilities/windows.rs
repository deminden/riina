//! Windows capabilities.
use super::Capabilities;

pub(super) const CAPABILITIES: Capabilities = Capabilities {
    platform: riina_ui::PlatformKind::Windows,
    primary_shortcut_is_meta: false,
    shortcut_glyphs: false,
    file_manager_name: "Explorer",
    recycle_bin: true,
    native_video_presentation: true,
    gpu_screenshot_is_rotated: true,
    manages_icc_profiles: false,
    sampled_video_material: true,
    places_windows_in_work_area: false,
    theme_from_portal: false,
    child_process_locale: "en_US.UTF-8",
    core_audio: false,
    bundle_resources: false,
    safari_extension: false,
};
