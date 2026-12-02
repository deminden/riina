use std::{io, os::windows::ffi::OsStrExt, path::PathBuf};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        UI::Shell::{
            ApplicationDestinations, IApplicationDestinations, SHARD_PATHW, SHAddToRecentDocs,
            SetCurrentProcessExplicitAppUserModelID,
        },
    },
    core::PCWSTR,
};

const APP_USER_MODEL_ID: &str = "org.riina.player";

pub fn initialize() -> io::Result<()> {
    let app_id = wide(APP_USER_MODEL_ID);
    // SAFETY: app_id is NUL-terminated UTF-16 and survives the process-identity call.
    unsafe { SetCurrentProcessExplicitAppUserModelID(PCWSTR(app_id.as_ptr())) }
        .map_err(io::Error::other)
}

pub fn register(files: &[PathBuf]) -> io::Result<()> {
    let _apartment = ShellApartment::new()?;
    for path in files {
        let path = path
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>();
        // SAFETY: SHARD_PATHW receives a live, NUL-terminated UTF-16 filesystem path.
        unsafe { SHAddToRecentDocs(SHARD_PATHW.0 as u32, Some(path.as_ptr().cast())) };
    }
    Ok(())
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

pub fn clear() -> io::Result<()> {
    crate::background::spawn_named("clear-recent-destinations", clear_on_shell_apartment)?
        .join()
        .map_err(|_| io::Error::other("Windows Shell recent-document worker panicked"))?
}

fn clear_on_shell_apartment() -> io::Result<()> {
    let _apartment = ShellApartment::new()?;
    // SAFETY: COM is initialized on this thread and the Shell class supports this interface.
    let destinations: IApplicationDestinations =
        unsafe { CoCreateInstance(&ApplicationDestinations, None, CLSCTX_INPROC_SERVER) }
            .map_err(io::Error::other)?;
    let app_id = wide(APP_USER_MODEL_ID);
    // SAFETY: the explicit app identity matches the process ID used for recent
    // file additions; the COM interface remains retained for both calls.
    unsafe {
        destinations
            .SetAppID(windows::core::PCWSTR(app_id.as_ptr()))
            .map_err(io::Error::other)?;
        destinations
            .RemoveAllDestinations()
            .map_err(io::Error::other)?;
    }
    Ok(())
}

struct ShellApartment;

impl ShellApartment {
    fn new() -> io::Result<Self> {
        // SAFETY: the reserved argument is null. The guard stays on the worker thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map_err(io::Error::other)?;
        Ok(Self)
    }
}

impl Drop for ShellApartment {
    fn drop(&mut self) {
        // SAFETY: COM is initialized on this thread and the guard balances it.
        unsafe { CoUninitialize() };
    }
}
