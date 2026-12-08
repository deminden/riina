//! Errors reported by the online subtitle providers.

use std::fmt;

/// Why an online subtitle search or download could not finish.
#[derive(Debug)]
pub(crate) enum SubtitleProviderError {
    /// A fixed sentence explaining why the request stopped.
    Rejected(&'static str),
    /// An operation failed; the text names the operation before its cause.
    Failed {
        operation: &'static str,
        detail: String,
    },
    /// The provider's HTTP API refused or failed the request.
    Api(String),
    /// Assrt answered with a status code that has no message of its own.
    Status(i64),
}

impl SubtitleProviderError {
    /// Report a failed `operation` with the cause that follows it.
    pub(crate) fn failed<E: fmt::Display>(operation: &'static str) -> impl FnOnce(E) -> Self {
        move |error| Self::Failed {
            operation,
            detail: error.to_string(),
        }
    }
}

impl fmt::Display for SubtitleProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(message) => formatter.write_str(message),
            Self::Failed { operation, detail } => write!(formatter, "{operation}: {detail}"),
            Self::Api(message) => formatter.write_str(message),
            Self::Status(code) => write!(formatter, "Assrt returned error {code}."),
        }
    }
}

impl std::error::Error for SubtitleProviderError {}

impl From<&'static str> for SubtitleProviderError {
    fn from(message: &'static str) -> Self {
        Self::Rejected(message)
    }
}

impl From<SubtitleProviderError> for String {
    fn from(error: SubtitleProviderError) -> Self {
        error.to_string()
    }
}
