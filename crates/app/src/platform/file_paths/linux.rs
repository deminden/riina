//! Linux volume metadata; Linux has no path aliases to resolve.
use crate::platform::unix::services;

/// Uses each operating system's mounted-volume metadata for IINA's remote-drive policy.
pub(crate) fn is_remote_volume(path: &std::path::Path) -> bool {
    services::is_remote_volume(path)
}

/// Linux paths have no alias form, so the path is returned unchanged.
pub(crate) fn resolve_alias_path(path: &str) -> String {
    path.to_owned()
}
