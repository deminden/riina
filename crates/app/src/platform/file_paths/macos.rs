//! macOS volume metadata and Finder aliases.
use crate::platform::unix::services;

/// Uses each operating system's mounted-volume metadata for IINA's remote-drive policy.
pub(crate) fn is_remote_volume(path: &std::path::Path) -> bool {
    services::is_remote_volume(path)
}

/// Resolves native path aliases before shared media discovery.
pub(crate) fn resolve_alias_path(path: &str) -> String {
    services::resolve_alias_path(path)
}
