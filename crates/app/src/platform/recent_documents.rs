//! The operating system's recent-documents list.

/// Assign the stable Shell identity used by Windows automatic Jump Lists.
pub(crate) fn initialize_recent_documents() {
    #[cfg(target_os = "windows")]
    if let Err(error) = super::windows::recent_documents::initialize() {
        crate::diagnostics::warn!(
            "Could not register the player for Windows recent documents: {error}"
        );
    }
}

/// Add opened media to the platform's recent documents.
pub(crate) fn remember_recent_documents<'a>(
    references: impl IntoIterator<Item = &'a str>,
) -> std::io::Result<()> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        super::desktop_recent::remember(
            references
                .into_iter()
                .filter_map(crate::file_actions::local_media_path),
        )
    }
    #[cfg(target_os = "macos")]
    {
        super::macos::recent_documents::remember(references)
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn native_recent_documents() -> std::io::Result<Vec<riina_core::RecentMedia>> {
    let main = objc2::MainThreadMarker::new().ok_or_else(|| {
        std::io::Error::other("Recent documents must be read on the macOS main thread")
    })?;
    Ok(super::macos::recent_documents::snapshot(main))
}

/// Clear this application's native recent-document list where the OS supports it.
pub(crate) fn clear_recent_documents() -> std::io::Result<()> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        super::desktop_recent::clear()
    }
    #[cfg(target_os = "macos")]
    {
        super::macos::recent_documents::clear()
    }
}

pub(crate) fn finish_recent_document_clears() {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    super::desktop_recent::finish_clears();
}
