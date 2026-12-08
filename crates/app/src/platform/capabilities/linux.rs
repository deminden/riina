//! Linux capabilities.
use super::Capabilities;

pub(super) const CAPABILITIES: Capabilities = Capabilities {
    platform: riina_ui::PlatformKind::Linux,
    primary_shortcut_is_meta: false,
    shortcut_glyphs: false,
    file_manager_name: "File Manager",
    recycle_bin: false,
    native_video_presentation: false,
    gpu_screenshot_is_rotated: false,
    manages_icc_profiles: false,
    sampled_video_material: false,
    places_windows_in_work_area: false,
    theme_from_portal: true,
    child_process_locale: "C.UTF-8",
    core_audio: false,
    bundle_resources: false,
    safari_extension: false,
};
