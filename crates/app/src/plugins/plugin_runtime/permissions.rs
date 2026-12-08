//! The requested/granted intersection is checked before a realm is created.
use crate::plugin_files::PluginFiles;

/// What a realm may open: its file roots, granted permissions and allowed network domains.
#[derive(Clone, Copy)]
pub(super) struct MediaAccess<'a> {
    pub(super) files: &'a PluginFiles,
    pub(super) permissions: AvailablePermissions,
    pub(super) allowed_domains: &'a [String],
}

#[derive(Clone, Copy, Default)]
pub(super) struct AvailablePermissions {
    pub(super) show_osd: bool,
    pub(super) show_alert: bool,
    pub(super) video_overlay: bool,
    pub(super) network_request: bool,
    pub(super) network_listener: bool,
    pub(super) file_system: bool,
    pub(super) process_execution: bool,
    pub(super) open_external: bool,
}

pub(super) fn reviewed_permissions(
    requested: &[String],
    granted: &[String],
) -> Result<AvailablePermissions, super::error::PluginRuntimeError> {
    let mut available = AvailablePermissions::default();
    for permission in requested {
        if !granted.iter().any(|grant| grant == permission) {
            return Err(super::error::PluginRuntimeError::PermissionNotGranted(
                permission.clone(),
            ));
        }
        match permission.as_str() {
            "show-osd" => available.show_osd = true,
            "show-alert" => available.show_alert = true,
            "video-overlay" => available.video_overlay = true,
            "network-request" => available.network_request = true,
            "network-listener" => available.network_listener = true,
            "file-system" => available.file_system = true,
            "process-execution" => available.process_execution = true,
            "open-external" => available.open_external = true,
            _ => {
                return Err(super::error::PluginRuntimeError::UnknownPermission(
                    permission.clone(),
                ));
            }
        }
    }
    Ok(available)
}
