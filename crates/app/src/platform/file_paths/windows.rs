//! Windows volume and Shell shortcut metadata.
use crate::platform::windows::services;

/// Uses each operating system's mounted-volume metadata for IINA's remote-drive policy.
pub(crate) fn is_remote_volume(path: &std::path::Path) -> bool {
    services::is_remote_volume(path)
}

/// Resolves native path aliases before shared media discovery.
pub(crate) fn resolve_alias_path(path: &str) -> String {
    services::resolve_shortcut_path(std::path::Path::new(path))
        .map(|resolved| resolved.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_owned())
}
