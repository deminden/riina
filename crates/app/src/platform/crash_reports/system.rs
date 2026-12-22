//! macOS and Linux desktops collect crash reports themselves.
use std::path::Path;

/// The operating system records native crashes on this platform.
pub(crate) fn install(_profile: &Path) {}
