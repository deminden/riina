//! macOS capabilities.
use super::Capabilities;

pub(super) const CAPABILITIES: Capabilities = Capabilities {
    platform: riina_ui::PlatformKind::Macos,
    primary_shortcut_is_meta: true,
    shortcut_glyphs: true,
    file_manager_name: "Finder",
    recycle_bin: false,
    native_video_presentation: false,
    gpu_screenshot_is_rotated: false,
    manages_icc_profiles: true,
    sampled_video_material: false,
    places_windows_in_work_area: true,
    theme_from_portal: false,
    child_process_locale: "en_US.UTF-8",
    core_audio: true,
    bundle_resources: true,
    safari_extension: true,
};
