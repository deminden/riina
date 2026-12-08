//! The AppKit recent-documents list.
use crate::platform::macos::recent_documents;

/// macOS needs no application identity before recording recent documents.
pub(crate) fn initialize_recent_documents() {}

/// Add opened media to the platform's recent documents.
pub(crate) fn remember_recent_documents<'a>(
    references: impl IntoIterator<Item = &'a str>,
) -> std::io::Result<()> {
    recent_documents::remember(references)
}

pub(crate) fn native_recent_documents() -> std::io::Result<Vec<riina_core::RecentMedia>> {
    let main = objc2::MainThreadMarker::new().ok_or_else(|| {
        std::io::Error::other("Recent documents must be read on the macOS main thread")
    })?;
    Ok(recent_documents::snapshot(main))
}

/// Clear this application's native recent-document list where the OS supports it.
pub(crate) fn clear_recent_documents() -> std::io::Result<()> {
    recent_documents::clear()
}

/// AppKit clears synchronously, so there is nothing left to finish.
pub(crate) fn finish_recent_document_clears() {}
