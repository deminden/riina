//! The STA owns the Shell dialog; its owner token retains the actual native window.
use crate::ui_dialogs::{FileFilter, OpenFiles, SaveFile, SelectionMode};
use slint::winit_030::winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    sync::Arc,
};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize,
    },
    UI::Shell::{
        Common::COMDLG_FILTERSPEC, FOS_ALLOWMULTISELECT, FOS_DONTADDTORECENT, FOS_FORCEFILESYSTEM,
        FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog,
        IFileDialog, IFileOpenDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName,
        SIGDN_FILESYSPATH,
    },
};
use windows::core::PCWSTR;

pub struct DialogOwner {
    _window: Arc<Window>,
    handle: isize,
}

impl DialogOwner {
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        // winit exposes the borrowed handle only on its event thread. Capture
        // its value here; the retained owner and close gate keep it valid in Show.
        let handle = match window
            .window_handle()
            .map_err(|error| error.to_string())?
            .as_raw()
        {
            RawWindowHandle::Win32(handle) => handle.hwnd.get(),
            _ => return Err("File dialogs require a Windows owner".into()),
        };
        Ok(Self {
            _window: window,
            handle,
        })
    }
}

pub(in crate::platform) fn window_enabled(window: &Window) -> bool {
    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return false;
    };
    // SAFETY: the retained window lends a live HWND on its event thread.
    unsafe {
        windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(HWND(
            handle.hwnd.get() as *mut _
        ))
        .as_bool()
    }
}

pub fn pick_folder(owner: &DialogOwner, title: &'static str) -> Result<Option<String>, String> {
    Ok(open_selection(owner, &OpenFiles::folders(title, false))?
        .into_iter()
        .next())
}

pub(super) fn open_selection(
    owner: &DialogOwner,
    picker: &OpenFiles,
) -> Result<Vec<String>, String> {
    let _apartment = Apartment::enter()?;
    // SAFETY: the apartment and retained owner outlive the dialog and its results.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| e.to_string())?;
        // Riina records accepted media through its own recent-file policy.
        let mut options = dialog.GetOptions().map_err(|error| error.to_string())?
            | FOS_FORCEFILESYSTEM
            | FOS_DONTADDTORECENT;
        if picker.allows_multiple() {
            options |= FOS_ALLOWMULTISELECT;
        }
        if matches!(picker.mode, SelectionMode::Folders { .. }) {
            options |= FOS_PICKFOLDERS;
        }
        dialog
            .SetOptions(options)
            .map_err(|error| error.to_string())?;
        let title = wide_string(picker.title);
        dialog
            .SetTitle(PCWSTR(title.as_ptr()))
            .map_err(|error| error.to_string())?;
        if let Some(filter) = picker.filter() {
            configure_picker(&dialog, filter)?;
        }
        if !show(&dialog, owner)? {
            return Ok(Vec::new());
        }
        let items = dialog.GetResults().map_err(|error| error.to_string())?;
        let mut result = Vec::new();
        for index in 0..items.GetCount().map_err(|error| error.to_string())? {
            let item = items.GetItemAt(index).map_err(|error| error.to_string())?;
            result.push(
                file_path(&item)?
                    .into_os_string()
                    .into_string()
                    .map_err(|_| "The path contains invalid Unicode")?,
            );
        }
        Ok(result)
    }
}

fn configure_picker(dialog: &IFileDialog, filter: FileFilter<'_>) -> Result<(), String> {
    let name = wide_string(filter.label);
    let patterns = filter
        .extensions
        .into_iter()
        .map(|ext| format!("*.{ext}"))
        .collect::<Vec<_>>();
    let patterns = wide_string(&patterns.join(";"));
    // SAFETY: this runs in the dialog's apartment and the filter strings
    // remain live during the shell call.
    unsafe {
        dialog
            .SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: PCWSTR(name.as_ptr()),
                pszSpec: PCWSTR(patterns.as_ptr()),
            }])
            .map_err(|error| error.to_string())?;
        if let Some(directory) = filter.directory {
            let path = directory
                .as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect::<Vec<_>>();
            // The current clip's folder takes precedence over the last picker location.
            if let Ok(folder) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(path.as_ptr()), None)
            {
                let _ = dialog.SetFolder(&folder);
            }
        }
    }
    Ok(())
}

pub(crate) fn save_destination(
    owner: &DialogOwner,
    file: &SaveFile,
) -> Result<Option<PathBuf>, String> {
    let _apartment = Apartment::enter()?;
    let title = wide_string(file.title);
    let name = wide_string(&file.name);
    let filter = wide_string(file.filter);
    let patterns = file
        .extensions()
        .map(|extension| format!("*.{extension}"))
        .collect::<Vec<_>>()
        .join(";");
    let pattern = wide_string(&patterns);
    let extension = wide_string(&file.extension);
    // SAFETY: the owner and the thread's apartment outlive the shell dialog.
    // The terminated UTF-16 buffers live through configuration and Show.
    unsafe {
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|error| error.to_string())?;
        let configure = || {
            let options = dialog.GetOptions()?
                | FOS_FORCEFILESYSTEM
                | FOS_PATHMUSTEXIST
                | FOS_OVERWRITEPROMPT
                | FOS_DONTADDTORECENT;
            dialog.SetOptions(options)?;
            dialog.SetTitle(PCWSTR(title.as_ptr()))?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: PCWSTR(filter.as_ptr()),
                pszSpec: PCWSTR(pattern.as_ptr()),
            }])?;
            dialog.SetDefaultExtension(PCWSTR(extension.as_ptr()))?;
            dialog.SetFileName(PCWSTR(name.as_ptr()))
        };
        configure().map_err(|error| error.to_string())?;
        if !show(&dialog, owner)? {
            return Ok(None);
        }
        let item = dialog.GetResult().map_err(|error| error.to_string())?;
        file_path(&item).map(Some)
    }
}

fn wide_string(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn show(dialog: &IFileDialog, owner: &DialogOwner) -> Result<bool, String> {
    // SAFETY: the token retains the dialog's native owner until Show returns.
    match unsafe { dialog.Show(Some(HWND(owner.handle as *mut _))) } {
        Ok(()) => Ok(true),
        Err(error) if error.code().0 as u32 == 0x8007_04c7 => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

fn file_path(item: &IShellItem) -> Result<PathBuf, String> {
    // SAFETY: COM gives the caller a terminated task-allocated buffer. Copy its
    // contents before freeing it, keeping the filesystem path in native encoding.
    unsafe {
        let path = item
            .GetDisplayName(SIGDN_FILESYSPATH)
            .map_err(|error| error.to_string())?;
        let result = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(result.into())
    }
}

struct Apartment;

impl Apartment {
    fn enter() -> Result<Self, String> {
        // SAFETY: the guard is created only after COM initializes this thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map(|()| Self)
            .map_err(|error| error.to_string())
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: the private guard remains on the thread that initialized COM.
        unsafe { CoUninitialize() }
    }
}
