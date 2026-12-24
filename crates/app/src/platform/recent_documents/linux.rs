//! The shared desktop recent-files list.
pub(crate) use crate::platform::desktop_recent::{
    clear_recent_documents, finish_recent_document_clears, remember_recent_documents,
};

/// Linux needs no application identity before recording recent files.
pub(crate) fn initialize_recent_documents() {}
