//! Errors from preparing and sending playlist edits.

use std::fmt;

/// Why a playlist edit could not be prepared or sent to the player.
#[derive(Debug)]
pub(crate) enum PlaylistEditError {
    /// A fixed sentence explaining why the edit stopped.
    Rejected(&'static str),
    /// The player refused the edit.
    Engine(riina_mpv::EngineError),
    /// The selected files could not be prepared.
    Media(crate::media_open::MediaOpenError),
    /// The files to add could not be listed; the text is the caller's.
    References(String),
    /// The background preparation could not start.
    Worker(std::io::Error),
    /// The completion could not be scheduled on the event loop.
    EventLoop(slint::EventLoopError),
}

impl fmt::Display for PlaylistEditError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(message) => formatter.write_str(message),
            Self::Engine(error) => error.fmt(formatter),
            Self::Media(error) => error.fmt(formatter),
            Self::References(message) => formatter.write_str(message),
            Self::Worker(error) => error.fmt(formatter),
            Self::EventLoop(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for PlaylistEditError {}

impl From<&'static str> for PlaylistEditError {
    fn from(message: &'static str) -> Self {
        Self::Rejected(message)
    }
}

impl From<riina_mpv::EngineError> for PlaylistEditError {
    fn from(error: riina_mpv::EngineError) -> Self {
        Self::Engine(error)
    }
}

impl From<crate::media_open::MediaOpenError> for PlaylistEditError {
    fn from(error: crate::media_open::MediaOpenError) -> Self {
        Self::Media(error)
    }
}

impl From<PlaylistEditError> for String {
    fn from(error: PlaylistEditError) -> Self {
        error.to_string()
    }
}
