//! The STA owns the Shell dialog; its owner token retains the actual native window.
use super::shell_items::ItemIdList;
use crate::platform::PlatformError;
use crate::ui_dialogs::{FileFilter, OpenFiles, SaveFile, SelectionMode};
use slint::SharedString;
use slint::winit_030::winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, sync::Arc};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize,
    },
    UI::Shell::{
        Common::COMDLG_FILTERSPEC, FILEOPENDIALOGOPTIONS, FOS_ALLOWMULTISELECT,
        FOS_DONTADDTORECENT, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST,
        FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog,
        IFileSaveDialog, IShellItem, SHCreateItemFromIDList, SIGDN_FILESYSPATH,
    },
};
use windows::core::PCWSTR;

const SERVICE: &str = "file dialog";

fn failed(cause: impl std::fmt::Display) -> PlatformError {
    PlatformError::failed(SERVICE, cause)
}

pub struct DialogOwner {
    _window: Arc<Window>,
    handle: isize,
}

impl DialogOwner {
    pub fn new(window: Arc<Window>) -> Result<Self, PlatformError> {
        // winit exposes the borrowed handle only on its event thread. Capture
        // its value here; the retained owner and close gate keep it valid in Show.
        let handle = match window.window_handle().map_err(failed)?.as_raw() {
            RawWindowHandle::Win32(handle) => handle.hwnd.get(),
            _ => {
                return Err(failed("File dialogs require a Windows owner"));
            }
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

pub fn pick_folder(
    owner: &DialogOwner,
    title: SharedString,
) -> Result<Option<String>, PlatformError> {
    let picker = OpenFiles {
        title,
        filter: SharedString::default(),
        mode: SelectionMode::Folders { multiple: false },
    };
    Ok(open_selection(owner, &picker)?.into_iter().next())
}

pub(super) fn open_selection(
    owner: &DialogOwner,
    picker: &OpenFiles,
) -> Result<Vec<String>, PlatformError> {
    let _apartment = Apartment::enter()?;
    // SAFETY: the apartment and retained owner outlive the dialog and its results.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(failed)?;
        let mut options = FILEOPENDIALOGOPTIONS::default();
        if picker.allows_multiple() {
            options |= FOS_ALLOWMULTISELECT;
        }
        if matches!(picker.mode, SelectionMode::Folders { .. }) {
            options |= FOS_PICKFOLDERS;
        }
        set_picker_options(&dialog, options).map_err(failed)?;
        let title = wide_string(&picker.title);
        dialog.SetTitle(PCWSTR(title.as_ptr())).map_err(failed)?;
        if let Some(filter) = picker.filter() {
            configure_picker(&dialog, filter)?;
        }
        if !show(&dialog, owner)? {
            return Ok(Vec::new());
        }
        let items = dialog.GetResults().map_err(failed)?;
        let mut result = Vec::new();
        for index in 0..items.GetCount().map_err(failed)? {
            let item = items.GetItemAt(index).map_err(failed)?;
            result.push(
                file_path(&item)?
                    .into_os_string()
                    .into_string()
                    .map_err(|_| failed("The path contains invalid Unicode"))?,
            );
        }
        Ok(result)
    }
}

fn configure_picker(dialog: &IFileDialog, filter: FileFilter<'_>) -> Result<(), PlatformError> {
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
            .map_err(failed)?;
        if let Some(directory) = filter.directory
            && let Ok(item) = ItemIdList::parse(directory)
        {
            // The current clip's folder takes precedence over the last picker location.
            if let Ok(folder) = SHCreateItemFromIDList::<IShellItem>(item.as_ptr()) {
                // The dialog opens in its default folder if this one cannot be set.
                let _ = dialog.SetFolder(&folder);
            }
        }
    }
    Ok(())
}

pub(crate) fn save_destination(
    owner: &DialogOwner,
    file: &SaveFile,
) -> Result<Option<PathBuf>, PlatformError> {
    let _apartment = Apartment::enter()?;
    let title = wide_string(&file.title);
    let name = wide_string(&file.name);
    let filter = wide_string(&file.filter);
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
        let dialog: IFileSaveDialog =
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).map_err(failed)?;
        let configure = || {
            set_picker_options(&dialog, FOS_PATHMUSTEXIST | FOS_OVERWRITEPROMPT)?;
            dialog.SetTitle(PCWSTR(title.as_ptr()))?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: PCWSTR(filter.as_ptr()),
                pszSpec: PCWSTR(pattern.as_ptr()),
            }])?;
            dialog.SetDefaultExtension(PCWSTR(extension.as_ptr()))?;
            dialog.SetFileName(PCWSTR(name.as_ptr()))
        };
        configure().map_err(failed)?;
        if !show(&dialog, owner)? {
            return Ok(None);
        }
        let item = dialog.GetResult().map_err(failed)?;
        file_path(&item).map(Some)
    }
}

fn set_picker_options(
    dialog: &IFileDialog,
    additional: FILEOPENDIALOGOPTIONS,
) -> windows::core::Result<()> {
    // Riina records accepted media through its own recent-file policy.
    // SAFETY: the retained native dialog is accessed on its own COM thread.
    unsafe {
        dialog.SetOptions(
            dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_DONTADDTORECENT | additional,
        )
    }
}

fn wide_string(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn show(dialog: &IFileDialog, owner: &DialogOwner) -> Result<bool, PlatformError> {
    // SAFETY: the token retains the dialog's native owner until Show returns.
    match unsafe { dialog.Show(Some(HWND(owner.handle as *mut _))) } {
        Ok(()) => Ok(true),
        Err(error) if error.code().0 as u32 == 0x8007_04c7 => Ok(false),
        Err(error) => Err(failed(error)),
    }
}

fn file_path(item: &IShellItem) -> Result<PathBuf, PlatformError> {
    // SAFETY: COM gives the caller a terminated task-allocated buffer. Copy its
    // contents before freeing it, keeping the filesystem path in native encoding.
    unsafe {
        let path = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(failed)?;
        let result = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(result.into())
    }
}

struct Apartment;

impl Apartment {
    fn enter() -> Result<Self, PlatformError> {
        // SAFETY: the guard is created only after COM initializes this thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map(|()| Self)
            .map_err(failed)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: the private guard remains on the thread that initialized COM.
        unsafe { CoUninitialize() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_flags_and_canonical_start_directory_use_the_shell() -> Result<(), String> {
        let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
        let folder = directory.path().join("Current media #50%");
        std::fs::create_dir(&folder).map_err(|error| error.to_string())?;
        let canonical = folder.canonicalize().map_err(|error| error.to_string())?;
        let _apartment = Apartment::enter()?;
        // SAFETY: both hidden dialogs are created, inspected and dropped on this STA.
        let (actual, selected) = unsafe {
            let open: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                    .map_err(|error| error.to_string())?;
            let save: IFileSaveDialog =
                CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)
                    .map_err(|error| error.to_string())?;
            set_picker_options(&open, FOS_ALLOWMULTISELECT).map_err(|error| error.to_string())?;
            set_picker_options(&save, FOS_OVERWRITEPROMPT).map_err(|error| error.to_string())?;
            configure_picker(
                &open,
                FileFilter {
                    label: "Subtitles",
                    extensions: vec!["srt"],
                    directory: Some(&canonical),
                },
            )?;
            let actual = [open.GetOptions(), save.GetOptions()];
            let selected = open.GetFolder().map_err(|error| error.to_string())?;
            (actual, file_path(&selected)?)
        };
        assert!(
            actual[0]
                .as_ref()
                .is_ok_and(|flags| flags.contains(FOS_DONTADDTORECENT | FOS_ALLOWMULTISELECT))
        );
        assert!(
            actual[1]
                .as_ref()
                .is_ok_and(|flags| flags.contains(FOS_DONTADDTORECENT | FOS_OVERWRITEPROMPT))
        );
        assert_eq!(
            selected.canonicalize().map_err(|error| error.to_string())?,
            canonical
        );
        Ok(())
    }
}
