//! Present a prepared JPEG to the Windows shell as an in-memory stream.

use std::sync::Arc;
use windows::{
    Storage::Streams::{IRandomAccessStream, RandomAccessStreamReference},
    Win32::{
        Foundation::E_OUTOFMEMORY,
        System::WinRT::{BSOS_DEFAULT, CreateRandomAccessStreamOverStream},
        UI::Shell::SHCreateMemStream,
    },
};

#[derive(Clone)]
pub(super) struct Thumbnail(Arc<[u8]>);

impl PartialEq for Thumbnail {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Thumbnail {
    pub(super) fn prepare(jpeg: Vec<u8>) -> Option<Self> {
        (!jpeg.is_empty()).then(|| Self(jpeg.into()))
    }

    pub(super) fn reference(&self) -> windows::core::Result<RandomAccessStreamReference> {
        // SAFETY: this call copies the initialized JPEG bytes into its own COM stream.
        let stream = unsafe { SHCreateMemStream(Some(&self.0)) }
            .ok_or_else(|| windows::core::Error::from_hresult(E_OUTOFMEMORY))?;
        // SAFETY: the live IStream is retained by the WinRT stream it encapsulates.
        let random_access: IRandomAccessStream =
            unsafe { CreateRandomAccessStreamOverStream(&stream, BSOS_DEFAULT) }?;
        RandomAccessStreamReference::CreateFromStream(&random_access)
    }
}
