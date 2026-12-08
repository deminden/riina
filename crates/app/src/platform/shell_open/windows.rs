//! Shell execution through the Win32 `open` verb.
use ::windows::{
    Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    core::{PCWSTR, w},
};
use std::{ffi::OsStr, os::windows::ffi::OsStrExt};

pub(crate) fn system_trash_name() -> &'static str {
    "Recycle Bin"
}

pub(super) fn open_shell_url(url: &url::Url) -> std::io::Result<()> {
    shell_open(
        OsStr::new(url.as_str()),
        "Could not open the URL with its system handler",
    )
}

pub(crate) fn open_associated_path(path: &std::path::Path) -> std::io::Result<()> {
    shell_open(
        path.as_os_str(),
        "Could not open the associated application",
    )
}

/// Pass one URL or path to the Shell `open` verb, which avoids shell interpretation.
fn shell_open(target: &OsStr, failure: &'static str) -> std::io::Result<()> {
    let target: Vec<u16> = target.encode_wide().chain(Some(0)).collect();
    // SAFETY: the owned UTF-16 target is NUL-terminated and live through the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(target.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        return Err(std::io::Error::other(failure));
    }
    Ok(())
}
