//! Errors from opening players and their windows.

use std::fmt;

/// Why a player could not be opened or brought forward.
#[derive(Debug)]
pub(crate) enum PlayerOpenError {
    /// A fixed sentence explaining why the request stopped.
    Rejected(&'static str),
    /// The preferences could not be located or read.
    Preferences(std::io::Error),
    /// A player window could not be created, shown or revealed.
    Window(slint::PlatformError),
    /// The platform could not create the player surface.
    Platform(crate::platform::PlatformError),
    /// A part that reports text failed; the text is its message.
    Message(String),
}

impl fmt::Display for PlayerOpenError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(message) => formatter.write_str(message),
            Self::Preferences(error) => error.fmt(formatter),
            Self::Window(error) => error.fmt(formatter),
            Self::Platform(error) => error.fmt(formatter),
            Self::Message(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for PlayerOpenError {}

impl From<&'static str> for PlayerOpenError {
    fn from(message: &'static str) -> Self {
        Self::Rejected(message)
    }
}

impl From<String> for PlayerOpenError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<std::io::Error> for PlayerOpenError {
    fn from(error: std::io::Error) -> Self {
        Self::Preferences(error)
    }
}

impl From<slint::PlatformError> for PlayerOpenError {
    fn from(error: slint::PlatformError) -> Self {
        Self::Window(error)
    }
}

impl From<crate::platform::PlatformError> for PlayerOpenError {
    fn from(error: crate::platform::PlatformError) -> Self {
        Self::Platform(error)
    }
}

impl From<PlayerOpenError> for String {
    fn from(error: PlayerOpenError) -> Self {
        error.to_string()
    }
}
