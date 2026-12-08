//! Errors in the command line Riina was started with.

use std::fmt;

/// Why the start-up arguments could not be accepted.
#[derive(Debug)]
pub(crate) enum ArgumentError {
    /// A fixed sentence naming the problem.
    Invalid(&'static str),
    /// An mpv option that Riina sets itself was given.
    ManagedOption(String),
    /// A yes/no mpv option received another value.
    ExpectsYesNo(&'static str),
    /// The desktop open request could not be read; the text is its message.
    Request(String),
}

impl fmt::Display for ArgumentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => formatter.write_str(message),
            Self::ManagedOption(name) => write!(formatter, "Riina manages the mpv {name} option"),
            Self::ExpectsYesNo(name) => {
                write!(formatter, "The mpv {name} option expects yes or no")
            }
            Self::Request(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for ArgumentError {}

impl From<&'static str> for ArgumentError {
    fn from(message: &'static str) -> Self {
        Self::Invalid(message)
    }
}

impl From<String> for ArgumentError {
    fn from(message: String) -> Self {
        Self::Request(message)
    }
}

impl From<ArgumentError> for String {
    fn from(error: ArgumentError) -> Self {
        error.to_string()
    }
}
