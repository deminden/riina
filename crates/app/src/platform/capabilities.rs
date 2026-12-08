//! Facts about the current platform that shared code branches on.
#[cfg_attr(target_os = "windows", path = "capabilities/windows.rs")]
#[cfg_attr(target_os = "macos", path = "capabilities/macos.rs")]
#[cfg_attr(target_os = "linux", path = "capabilities/linux.rs")]
mod native;

/// What the current platform provides, expects or calls things.
#[derive(Debug)]
pub(crate) struct Capabilities {
    /// The platform the Slint markup branches on, set once per window.
    pub(crate) platform: riina_ui::PlatformKind,
    /// Command (Slint's Meta) is the primary shortcut modifier.
    pub(crate) primary_shortcut_is_meta: bool,
    /// Shortcuts are shown with the system's modifier glyphs.
    pub(crate) shortcut_glyphs: bool,
    /// The name users know the system file manager by.
    pub(crate) file_manager_name: &'static str,
    /// Removed files go to the Recycle Bin rather than a Trash folder.
    pub(crate) recycle_bin: bool,
    /// mpv can present into a native child window of the player.
    pub(crate) native_video_presentation: bool,
    /// A GPU screenshot already has the picture rotation applied.
    pub(crate) gpu_screenshot_is_rotated: bool,
    /// The window server applies the display's ICC profile.
    pub(crate) manages_icc_profiles: bool,
    /// Shared video materials use the sampled-video step and film grain.
    pub(crate) sampled_video_material: bool,
    /// New windows are placed within the work area instead of the desktop bounds.
    pub(crate) places_windows_in_work_area: bool,
    /// The desktop theme is read from the settings portal, not from the window.
    pub(crate) theme_from_portal: bool,
    /// The UTF-8 locale that plugin child processes run under.
    pub(crate) child_process_locale: &'static str,
    /// mpv outputs audio through Core Audio.
    pub(crate) core_audio: bool,
    /// Packaged resources live in an application bundle's Resources folder.
    pub(crate) bundle_resources: bool,
    /// Safari can host the browser extension.
    pub(crate) safari_extension: bool,
}

/// The capabilities of the platform this build runs on.
pub(crate) const fn capabilities() -> &'static Capabilities {
    &native::CAPABILITIES
}

#[cfg(test)]
mod tests {
    use super::capabilities;

    #[test]
    fn capabilities_describe_the_build_target() {
        let capabilities = capabilities();
        assert_eq!(
            capabilities.platform == riina_ui::PlatformKind::Macos,
            cfg!(target_os = "macos")
        );
        assert_eq!(
            capabilities.primary_shortcut_is_meta,
            cfg!(target_os = "macos")
        );
        assert_eq!(capabilities.recycle_bin, cfg!(target_os = "windows"));
        assert_eq!(
            capabilities.native_video_presentation,
            cfg!(target_os = "windows")
        );
    }
}
