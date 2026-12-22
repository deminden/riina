//! Keep a local record of crashes that never reach the Rust panic hook.
#[cfg_attr(target_os = "windows", path = "crash_reports/windows.rs")]
#[cfg_attr(not(target_os = "windows"), path = "crash_reports/system.rs")]
mod native;
pub(crate) use native::install;
