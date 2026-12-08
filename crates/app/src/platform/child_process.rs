//! OS ownership and nonblocking reads for helper processes.
#[cfg_attr(target_os = "windows", path = "child_process/windows.rs")]
#[cfg_attr(
    any(target_os = "macos", target_os = "linux"),
    path = "child_process/unix.rs"
)]
mod native;
pub(crate) use native::ProcessGroup;
#[cfg(target_os = "windows")]
pub(crate) mod windows_job;
use std::{
    io::{self, Read},
    process::{Child, Command},
};

pub(crate) trait OutputPipe: Read {
    fn prepare(&self) -> io::Result<()>;
    fn read_available(&mut self, buffer: &mut [u8]) -> io::Result<usize>;
}
