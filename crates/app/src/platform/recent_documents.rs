//! The operating system's recent-documents list.
#[cfg_attr(target_os = "windows", path = "recent_documents/windows.rs")]
#[cfg_attr(target_os = "macos", path = "recent_documents/macos.rs")]
#[cfg_attr(target_os = "linux", path = "recent_documents/linux.rs")]
mod native;
#[cfg(target_os = "macos")]
pub(crate) use native::native_recent_documents;
pub(crate) use native::{
    clear_recent_documents, finish_recent_document_clears, initialize_recent_documents,
    remember_recent_documents,
};
