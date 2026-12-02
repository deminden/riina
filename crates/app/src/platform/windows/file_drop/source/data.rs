//! Offer ordered media references through a single Shell data object.
use super::super::payload::{self, Kind};
use crate::platform::clipboard::uri_list;
use std::{mem::size_of, path::Path};
use windows::{
    Win32::{
        Foundation::E_INVALIDARG,
        System::Com::IDataObject,
        UI::Shell::{DROPFILES, SHCreateDataObject},
    },
    core::{BOOL, Result},
};

pub(super) fn from_references(paths: &[String]) -> Result<IDataObject> {
    if paths.is_empty() || paths.iter().any(|path| path.contains('\0')) {
        return Err(E_INVALIDARG.into());
    }
    let uris = uri_list::encode(paths).ok_or(E_INVALIDARG)?;
    // SAFETY: no Shell items or delegated data object are supplied. SetData fills the object.
    let data: IDataObject = unsafe { SHCreateDataObject(None, None, None::<&IDataObject>) }?;
    payload::set_data(&data, Kind::UriList, &[uris.as_bytes(), b"\0"].concat())?;
    let text = paths.join("\r\n");
    payload::set_data(&data, Kind::Text, &wide_bytes([text.as_str()]))?;
    if paths.iter().all(|path| Path::new(path).is_absolute()) {
        set_file_list(&data, paths)?;
    }
    Ok(data)
}

fn wide_bytes<'a>(lines: impl IntoIterator<Item = &'a str>) -> Vec<u8> {
    lines
        .into_iter()
        .flat_map(|line| line.encode_utf16().chain([0]).flat_map(u16::to_le_bytes))
        .collect()
}

fn set_file_list(data: &IDataObject, paths: &[String]) -> Result<()> {
    let header = DROPFILES {
        pFiles: size_of::<DROPFILES>() as u32,
        fWide: BOOL(1),
        ..Default::default()
    };
    // SAFETY: DROPFILES is packed and all fields are initialized.
    let header = unsafe {
        std::slice::from_raw_parts((&raw const header).cast::<u8>(), size_of::<DROPFILES>())
    };
    let names = wide_bytes(paths.iter().map(String::as_str));
    payload::set_data(data, Kind::Files, &[header, &names, &[0, 0]].concat())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::windows::file_drop::Apartment;

    #[test]
    fn drag_data_preserves_mixed_order_and_offers_hdrop_for_local_only() -> Result<()> {
        let _ole = Apartment::new()?;
        let local = r"C:\Media\Caf? #1.avi".to_owned();
        let stream = "https://example.test/video.mkv?sig=A%2fb+Z".to_owned();
        let paths = [local.clone(), stream, local.clone()];
        let mixed = from_references(&paths)?;
        let read = |object: &IDataObject, kind| {
            payload::available(object)
                .into_iter()
                .find(|format| format.kind == kind)
                .map(|format| format.read(object))
        };
        assert_eq!(
            read(&mixed, Kind::UriList),
            Some(vec![
                local.replace(std::path::MAIN_SEPARATOR, "/").into(),
                paths[1].as_str().into(),
                local.replace(std::path::MAIN_SEPARATOR, "/").into()
            ])
        );
        assert_eq!(
            read(&mixed, Kind::Text),
            Some(paths.iter().map(std::ffi::OsString::from).collect())
        );
        assert!(read(&mixed, Kind::Files).is_none_or(|paths| paths.is_empty()));
        let files = from_references(std::slice::from_ref(&local))?;
        assert_eq!(read(&files, Kind::Files), Some(vec![local.into()]));
        Ok(())
    }
}
