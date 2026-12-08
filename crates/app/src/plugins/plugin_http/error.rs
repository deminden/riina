//! Failures of plugin HTTP and XML-RPC requests, with the text plugins have always seen.
use std::fmt;

#[derive(Debug)]
pub(crate) enum PluginHttpError {
    /// A fixed sentence that says why the request was refused.
    Rejected(&'static str),
    /// An operation failed; shown as `operation: detail`.
    Failed {
        operation: &'static str,
        detail: String,
    },
    /// A value could not be parsed; shown as the parser reported it.
    Invalid(String),
    /// A download returned a status other than success.
    DownloadStatus(String),
}

impl PluginHttpError {
    /// Wrap a failure with the operation that hit it.
    pub(crate) fn failed<E: fmt::Display>(operation: &'static str) -> impl FnOnce(E) -> Self {
        move |error| Self::Failed {
            operation,
            detail: error.to_string(),
        }
    }

    /// Keep a parser's own message.
    pub(crate) fn invalid(error: impl fmt::Display) -> Self {
        Self::Invalid(error.to_string())
    }
}

impl fmt::Display for PluginHttpError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(message) => formatter.write_str(message),
            Self::Failed { operation, detail } => write!(formatter, "{operation}: {detail}"),
            Self::Invalid(detail) => formatter.write_str(detail),
            Self::DownloadStatus(status) => {
                write!(formatter, "HTTP download failed with status {status}")
            }
        }
    }
}

impl std::error::Error for PluginHttpError {}

impl From<&'static str> for PluginHttpError {
    fn from(message: &'static str) -> Self {
        Self::Rejected(message)
    }
}
