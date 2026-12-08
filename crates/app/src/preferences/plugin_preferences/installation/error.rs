//! Errors from importing and installing a plugin package in Settings.

use std::fmt;

/// Why a plugin package could not be staged, reviewed or installed.
#[derive(Debug)]
pub(super) enum InstallError {
    /// An operation failed; the text names it before its cause.
    Failed {
        operation: &'static str,
        detail: String,
    },
    /// The downloaded package is not the one the listing named.
    Mismatch { found: String, expected: String },
    /// The Settings window could not own the dialog.
    Window(slint::PlatformError),
    /// The background work could not start.
    Worker(std::io::Error),
    /// The background work ended without a result.
    Interrupted(tokio::sync::oneshot::error::RecvError),
    /// The plugin catalogue or package service failed.
    Package(crate::plugin_packages::PluginPackageError),
    /// A part that reports text failed; the text is its message.
    Message(String),
}

impl InstallError {
    /// Report a failed `operation` with the cause that follows it.
    pub(super) fn failed<E: fmt::Display>(operation: &'static str) -> impl FnOnce(E) -> Self {
        move |cause| Self::Failed {
            operation,
            detail: cause.to_string(),
        }
    }
}

impl fmt::Display for InstallError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed { operation, detail } => write!(formatter, "{operation}: {detail}"),
            Self::Mismatch { found, expected } => write!(
                formatter,
                "The downloaded package identifies itself as {found}, but the listing is for \
                 {expected}."
            ),
            Self::Window(error) => error.fmt(formatter),
            Self::Worker(error) => error.fmt(formatter),
            Self::Interrupted(error) => error.fmt(formatter),
            Self::Package(error) => error.fmt(formatter),
            Self::Message(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for InstallError {}

impl From<String> for InstallError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<crate::plugin_packages::PluginPackageError> for InstallError {
    fn from(error: crate::plugin_packages::PluginPackageError) -> Self {
        Self::Package(error)
    }
}

impl From<slint::PlatformError> for InstallError {
    fn from(error: slint::PlatformError) -> Self {
        Self::Window(error)
    }
}
