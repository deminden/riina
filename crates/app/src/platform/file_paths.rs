//! Native path metadata used by shared media discovery.
#[cfg_attr(target_os = "windows", path = "file_paths/windows.rs")]
#[cfg_attr(target_os = "macos", path = "file_paths/macos.rs")]
#[cfg_attr(target_os = "linux", path = "file_paths/linux.rs")]
mod native;
pub(crate) use native::{is_remote_volume, resolve_alias_path};
