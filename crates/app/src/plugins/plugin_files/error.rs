//! Failures of the plugin file API. `Display` is the text plugins see.
use std::fmt;

#[derive(Debug)]
pub(crate) enum PluginFileError {
    /// The path is not in plugin storage, or no longer exists.
    NotFound(&'static str),
    /// The content or listing is larger than the API allows.
    TooLarge(&'static str),
    /// The path resolves outside the directory it must stay inside.
    OutsideContainment(&'static str),
    /// A directory entry resolved outside the listed root.
    EscapedRoot(String),
    /// The request breaks a rule of the API.
    Rejected(&'static str),
    /// The options argument is not valid JSON.
    InvalidOptions(String),
    /// No external track has the requested alias and identifier.
    MissingTrack(String),
    /// Text could not be decoded.
    Encoding(super::encoding::TextDecodeError),
    /// A result could not be encoded as JSON.
    Encode(serde_json::Error),
    /// The shared player context was poisoned by a panic.
    ContextPoisoned,
    /// An operating-system operation failed.
    Failed {
        operation: &'static str,
        detail: String,
    },
}

impl PluginFileError {
    pub(crate) fn failed(operation: &'static str, error: impl fmt::Display) -> Self {
        Self::Failed {
            operation,
            detail: error.to_string(),
        }
    }
}

impl fmt::Display for PluginFileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(message)
            | Self::TooLarge(message)
            | Self::OutsideContainment(message)
            | Self::Rejected(message) => formatter.write_str(message),
            Self::EscapedRoot(detail) => {
                write!(formatter, "Directory entry escaped its root: {detail}")
            }
            Self::InvalidOptions(detail) => write!(formatter, "Invalid file options: {detail}"),
            Self::MissingTrack(track) => write!(formatter, "No external track exists for {track}"),
            Self::Encoding(error) => error.fmt(formatter),
            Self::Encode(error) => error.fmt(formatter),
            Self::ContextPoisoned => formatter.write_str("Player file context was poisoned"),
            Self::Failed { operation, detail } => {
                write!(formatter, "Could not {operation}: {detail}")
            }
        }
    }
}

impl std::error::Error for PluginFileError {}
