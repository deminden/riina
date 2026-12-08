//! Errors reported by platform services.

use std::fmt;

/// Why a platform service could not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PlatformErrorKind {
    /// The service failed; the text is what it reported.
    Failed(String),
}

/// A platform service failure, named by the service that reported it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlatformError {
    pub(crate) service: &'static str,
    pub(crate) kind: PlatformErrorKind,
}

impl PlatformError {
    /// Report a failure whose text is `cause`, as the service gave it.
    pub(crate) fn failed(service: &'static str, cause: impl fmt::Display) -> Self {
        Self {
            service,
            kind: PlatformErrorKind::Failed(cause.to_string()),
        }
    }
}

impl fmt::Display for PlatformError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            PlatformErrorKind::Failed(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for PlatformError {}

impl From<PlatformError> for String {
    fn from(error: PlatformError) -> Self {
        error.to_string()
    }
}
