use super::shell_items::Apartment;
use std::{
    ffi::OsStr,
    io,
    mem::ManuallyDrop,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, CoCreateInstance,
                StructuredStorage::{
                    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
                    PropVariantClear,
                },
            },
            Variant::VT_LPWSTR,
        },
        UI::Shell::{
            ApplicationDestinations, IApplicationDestinations, IShellLinkA, IShellLinkW,
            PropertiesSystem::{IPropertyStore, PSGetPropertyKeyFromName},
            SHARD_APPIDINFOLINK, SHARDAPPIDINFOLINK, SHAddToRecentDocs, SHStrDupW,
            SetCurrentProcessExplicitAppUserModelID, ShellLink,
        },
    },
    core::{Interface, PCWSTR, w},
};

pub(super) const APP_USER_MODEL_ID: &str = "org.riina.player";

pub fn initialize() -> io::Result<()> {
    let app_id = wide(APP_USER_MODEL_ID);
    // SAFETY: app_id is NUL-terminated UTF-16 and survives the process-identity call.
    unsafe { SetCurrentProcessExplicitAppUserModelID(PCWSTR(app_id.as_ptr())) }
        .map_err(io::Error::other)
}

pub fn register(files: &[PathBuf]) -> io::Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let _apartment = Apartment::initialize()?;
    let executable = terminated(std::env::current_exe()?.as_os_str())?;
    let app_id = wide(APP_USER_MODEL_ID);
    let title_key = title_property_key()?;
    let mut first_error = None;
    for path in files {
        let destination = destination_link(PCWSTR(executable.as_ptr()), &title_key, path)
            .and_then(|link| add_destination(&link, PCWSTR(app_id.as_ptr())));
        if let Err(error) = destination {
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

fn title_property_key() -> io::Result<PROPERTYKEY> {
    let mut key = PROPERTYKEY::default();
    // SAFETY: System.Title is a static wide string and key is writable.
    unsafe { PSGetPropertyKeyFromName(w!("System.Title"), &mut key) }.map_err(io::Error::other)?;
    Ok(key)
}

fn destination_link(
    executable: PCWSTR,
    title_key: &PROPERTYKEY,
    path: &Path,
) -> io::Result<IShellLinkW> {
    let filename = path
        .file_name()
        .filter(|_| path.is_absolute())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected an absolute file path",
            )
        })?;
    let arguments = quoted_path(path)?;
    let title = terminated(filename)?;
    // SAFETY: COM is initialized on this thread. The retained link and its
    // terminated arguments remain live through the native calls.
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(io::Error::other)?;
        link.SetPath(executable).map_err(io::Error::other)?;
        link.SetArguments(PCWSTR(arguments.as_ptr()))
            .map_err(io::Error::other)?;
        link.SetIconLocation(executable, 0)
            .map_err(io::Error::other)?;
        let properties: IPropertyStore = link.cast().map_err(io::Error::other)?;
        let owned_title = SHStrDupW(PCWSTR(title.as_ptr())).map_err(io::Error::other)?;
        let mut title_property = PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_LPWSTR,
                    Anonymous: PROPVARIANT_0_0_0 {
                        pwszVal: owned_title,
                    },
                    ..Default::default()
                }),
            },
        };
        let stored = properties.SetValue(title_key, &title_property);
        let cleared = PropVariantClear(&mut title_property);
        stored.map_err(io::Error::other)?;
        cleared.map_err(io::Error::other)?;
        properties.Commit().map_err(io::Error::other)?;
        Ok(link)
    }
}

fn add_destination(link: &IShellLinkW, app_id: PCWSTR) -> io::Result<()> {
    let shell_link: IShellLinkA = link.cast().map_err(io::Error::other)?;
    let destination = SHARDAPPIDINFOLINK {
        psl: ManuallyDrop::new(Some(shell_link)),
        pszAppID: app_id,
    };
    // SAFETY: the structure owns a live link and the caller retains the
    // terminated app ID for the synchronous Shell call.
    unsafe {
        SHAddToRecentDocs(
            SHARD_APPIDINFOLINK.0 as u32,
            Some((&raw const destination).cast()),
        );
    }
    drop(ManuallyDrop::into_inner(destination.psl));
    Ok(())
}

fn terminated(value: &OsStr) -> io::Result<Vec<u16>> {
    let mut text: Vec<_> = value.encode_wide().collect();
    if text.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Unexpected NUL character",
        ));
    }
    text.push(0);
    Ok(text)
}

fn quoted_path(path: &Path) -> io::Result<Vec<u16>> {
    let quote = u16::from(b'"');
    let path: Vec<_> = path.as_os_str().encode_wide().collect();
    // Filenames cannot contain quotes or a trailing directory separator.
    if path.iter().any(|unit| [0, quote].contains(unit))
        || path.last() == Some(&u16::from(b'\\'))
        || path.last() == Some(&u16::from(b'/'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid recent file path",
        ));
    }
    Ok(std::iter::once(quote)
        .chain(path)
        .chain([quote, 0])
        .collect())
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

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::StructuredStorage::PropVariantToString;

    #[test]
    fn recent_destination_targets_riina_with_one_unicode_file_argument() {
        let _apartment = Apartment::initialize().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let filename = "Épisode 界 #%.mkv";
        let file = directory.path().join(filename);
        std::fs::write(&file, []).unwrap();
        let executable_path = std::env::current_exe().unwrap();
        let executable = terminated(executable_path.as_os_str()).unwrap();
        let key = title_property_key().unwrap();
        let link = destination_link(PCWSTR(executable.as_ptr()), &key, &file).unwrap();
        let mut target = [0; 1024];
        let mut arguments = [0; 1024];
        let mut title = [0; 1024];
        // SAFETY: the retained link and its property store write to live buffers.
        unsafe {
            link.GetPath(&mut target, std::ptr::null_mut(), 0).unwrap();
            link.GetArguments(&mut arguments).unwrap();
            let properties: IPropertyStore = link.cast().unwrap();
            let mut property = properties.GetValue(&key).unwrap();
            let result = PropVariantToString(&property, &mut title);
            PropVariantClear(&mut property).unwrap();
            result.unwrap();
        }
        let target_path = PathBuf::from(string(&target));
        assert_eq!(
            target_path.canonicalize().unwrap(),
            executable_path.canonicalize().unwrap()
        );
        assert_eq!(
            string(&arguments),
            format!("\"{}\"", file.to_str().unwrap())
        );
        assert_eq!(string(&title), filename);
    }

    fn string(buffer: &[u16]) -> String {
        String::from_utf16(&buffer[..buffer.iter().position(|&unit| unit == 0).unwrap()]).unwrap()
    }
}
