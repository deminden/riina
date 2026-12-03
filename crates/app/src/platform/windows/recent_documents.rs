use super::shell_items::{Apartment, ItemIdList};
use std::{io, path::PathBuf};
use windows::{
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::Shell::{
            ApplicationDestinations, IApplicationDestinations, SHARD_APPIDINFOIDLIST,
            SHARDAPPIDINFOIDLIST, SHAddToRecentDocs, SetCurrentProcessExplicitAppUserModelID,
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
    let _apartment = Apartment::initialize()?;
    let app_id = wide(APP_USER_MODEL_ID);
    let mut first_error = None;
    for path in files {
        match ItemIdList::parse(path) {
            Ok(item) => {
                let destination = SHARDAPPIDINFOIDLIST {
                    pidl: item.as_ptr(),
                    pszAppID: PCWSTR(app_id.as_ptr()),
                };
                // SAFETY: the item ID and terminated app ID both outlive the Shell call.
                unsafe {
                    SHAddToRecentDocs(
                        SHARD_APPIDINFOIDLIST.0 as u32,
                        Some((&raw const destination).cast()),
                    );
                }
            }
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    first_error.map_or(Ok(()), Err)
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

pub fn clear() -> io::Result<()> {
    let _apartment = Apartment::initialize()?;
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
