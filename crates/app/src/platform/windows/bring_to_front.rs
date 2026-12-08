//! Bring every visible Riina player window forward across independent sessions.

use crate::platform::PlatformError;
use slint::winit_030::{WinitWindowAccessor, winit};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GA_ROOTOWNER, GetAncestor, GetWindowThreadProcessId, HWND_TOP, IsIconic,
            IsWindowVisible, SW_MINIMIZE, SW_RESTORE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos, ShowWindowAsync,
        },
    },
    core::{BOOL, PWSTR},
};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

const SERVICE: &str = "window activation";

fn failed(cause: impl std::fmt::Display) -> PlatformError {
    PlatformError::failed(SERVICE, cause)
}

/// Restore and raise every visible window from this exact Riina binary,
/// then focus the window whose menu received the command.
pub(crate) fn bring_all_riina_windows_to_front(
    window: &slint::Window,
) -> Result<(), PlatformError> {
    window
        .with_winit_window(bring_all_native_windows_to_front)
        .flatten()
        .ok_or_else(|| failed("Could not access the active Riina window"))?
}

fn bring_all_native_windows_to_front(
    active: &winit::window::Window,
) -> Option<Result<(), PlatformError>> {
    let active = hwnd(active)?;
    let mut matching = match matching_visible_windows() {
        Ok(windows) => windows,
        Err(error) => return Some(Err(error)),
    };

    if let Some(index) = matching.iter().position(|window| *window == active) {
        let active_window = matching.remove(index);
        matching.push(active_window);
    }
    for candidate in matching {
        // SAFETY: IsIconic only queries the enumerated HWND and accepts stale handles.
        if unsafe { IsIconic(candidate) }.as_bool() {
            // SAFETY: candidate is a visible top-level Riina HWND from EnumWindows.
            let restored = unsafe { ShowWindowAsync(candidate, SW_RESTORE) }.as_bool();
            if !restored {
                crate::diagnostics::warn!("Windows rejected a Riina window restore request");
            }
        }
        // SAFETY: candidate remains a live HWND from EnumWindows. Async posting
        // avoids blocking on a sibling player; flags preserve geometry and defer
        // activation until the invoking player is raised.
        let raised = unsafe {
            SetWindowPos(
                candidate,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )
        };
        if let Err(error) = raised {
            return Some(Err(failed(format_args!(
                "Could not raise a Riina window: {error}"
            ))));
        }
    }
    // The menu action is user initiated. Windows still enforces foreground
    // activation rules, and owned dialogs retain their native z-order relation.
    // SAFETY: active is the HWND of the borrowed Winit window for this call.
    if !unsafe { SetForegroundWindow(active) }.as_bool() {
        return Some(Err(failed(
            "Windows did not allow the active Riina window to focus",
        )));
    }
    Some(Ok(()))
}

pub(crate) fn minimize_all_riina_windows() -> Result<(), PlatformError> {
    for window in matching_visible_windows()? {
        // SAFETY: EnumWindows supplied a visible window from this exact binary.
        // Owned transparent popups must follow their owner; minimizing them
        // independently can leave video and controls in different restore states.
        if unsafe { GetAncestor(window, GA_ROOTOWNER) } == window {
            // SAFETY: this HWND came from top-level enumeration and is passed by value.
            let minimized = unsafe { ShowWindowAsync(window, SW_MINIMIZE) }.as_bool();
            if !minimized {
                crate::diagnostics::warn!("Windows rejected a Riina window minimize request");
            }
        }
    }
    Ok(())
}

fn matching_visible_windows() -> Result<Vec<HWND>, PlatformError> {
    let executable = std::env::current_exe().map_err(failed)?;
    let mut candidates = Vec::new();
    // SAFETY: EnumWindows invokes the callback synchronously; candidates remains
    // uniquely borrowed until enumeration returns.
    unsafe {
        EnumWindows(
            Some(collect_window),
            LPARAM((&mut candidates as *mut Vec<(HWND, u32)>) as isize),
        )
    }
    .map_err(|error| failed(format_args!("Could not enumerate Riina windows: {error}")))?;
    Ok(candidates
        .into_iter()
        // SAFETY: the visibility query accepts an HWND value and returns false if it is stale.
        .filter(|(candidate, _)| unsafe { IsWindowVisible(*candidate) }.as_bool())
        .filter(|(_, process_id)| {
            process_image_path(*process_id)
                .as_deref()
                .is_some_and(|path| same_executable(path, &executable))
        })
        .map(|(window, _)| window)
        .collect())
}

unsafe extern "system" fn collect_window(window: HWND, parameter: LPARAM) -> BOOL {
    // SAFETY: the synchronous EnumWindows call holds the unique Vec borrow until
    // enumeration returns and uses that same Vec pointer for each callback.
    let windows = unsafe { &mut *(parameter.0 as *mut Vec<(HWND, u32)>) };
    let mut process_id = 0;
    // SAFETY: process_id is writable and window is supplied by EnumWindows.
    if unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) } != 0 {
        windows.push((window, process_id));
    }
    BOOL(1)
}

fn process_image_path(process_id: u32) -> Option<String> {
    // SAFETY: this requests only the documented query right for a process that
    // owns a currently enumerated top-level window.
    let process =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }.ok()?;
    let mut path = vec![0u16; 32_768];
    let mut length = u32::try_from(path.len()).ok()?;
    // SAFETY: path has writable capacity and length describes that capacity.
    let result = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    };
    // SAFETY: process is the owned handle returned by OpenProcess.
    if let Err(error) = unsafe { CloseHandle(process) } {
        crate::diagnostics::warn!("Could not release the process query handle: {error}");
    }
    result.ok()?;
    path.truncate(usize::try_from(length).ok()?);
    Some(String::from_utf16_lossy(&path))
}

fn same_executable(candidate: &str, expected: &Path) -> bool {
    candidate.eq_ignore_ascii_case(&expected.to_string_lossy())
}

fn hwnd(window: &winit::window::Window) -> Option<HWND> {
    let handle = window.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::same_executable;
    use std::path::Path;

    #[test]
    fn riina_process_matching_uses_a_case_insensitive_full_path() {
        assert!(same_executable(
            r"C:\CODEX\WIINA\TARGET\DEBUG\RIINA.EXE",
            Path::new(r"c:\codex\wiina\target\debug\riina.exe")
        ));
        assert!(!same_executable(
            r"C:\other\riina.exe",
            Path::new(r"c:\codex\wiina\target\debug\riina.exe")
        ));
    }
}
