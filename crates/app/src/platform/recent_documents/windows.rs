//! Windows Jump List identity plus the shared desktop recent-files list.
pub(crate) use crate::platform::desktop_recent::{
    clear_recent_documents, finish_recent_document_clears, remember_recent_documents,
};

/// Assign the stable Shell identity used by Windows automatic Jump Lists.
pub(crate) fn initialize_recent_documents() {
    if let Err(error) = crate::platform::windows::recent_documents::initialize() {
        crate::diagnostics::warn!(
            "Could not register the player for Windows recent documents: {error}"
        );
    }
}
