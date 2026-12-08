//! The shared desktop recent-files list.
use crate::platform::desktop_recent;

/// Linux needs no application identity before recording recent files.
pub(crate) fn initialize_recent_documents() {}

/// Add opened media to the platform's recent documents.
pub(crate) fn remember_recent_documents<'a>(
    references: impl IntoIterator<Item = &'a str>,
) -> std::io::Result<()> {
    desktop_recent::remember(
        references
            .into_iter()
            .filter_map(crate::file_actions::local_media_path),
    )
}

/// Clear this application's native recent-document list where the OS supports it.
pub(crate) fn clear_recent_documents() -> std::io::Result<()> {
    desktop_recent::clear()
}

pub(crate) fn finish_recent_document_clears() {
    desktop_recent::finish_clears();
}
