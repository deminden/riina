//! Report a failure that stops the application before any window exists.
#[cfg_attr(target_os = "windows", path = "fatal_error/windows.rs")]
#[cfg_attr(not(target_os = "windows"), path = "fatal_error/dialog.rs")]
mod native;
pub(crate) use native::show_fatal_error;
