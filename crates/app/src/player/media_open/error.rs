//! Failures while preparing or opening media, with the text the player has always shown.
use std::{fmt, io};

#[derive(Debug)]
pub(crate) enum MediaOpenError {
    /// The selection was cancelled before it finished.
    Cancelled,
    /// A fixed sentence that says why the media could not be opened.
    Rejected(&'static str),
    /// The playback engine refused the command.
    Engine(riina_mpv::EngineError),
    /// The player window could not be shown.
    Window(slint::PlatformError),
    /// The saved preferences could not be read.
    Preferences(io::Error),
    /// A network reference is not a usable stream address.
    StreamAddress(riina_core::media_reference::NetworkUrlError),
    /// Shared media discovery failed.
    Discovery(riina_core::file_selection::SelectionError),
    /// An internet shortcut file could not be read.
    ShortcutRead(io::Error),
    /// A dropped 3D LUT could not become a filter.
    Lut(riina_core::video_filters::FilterPresetError),
    /// Background work could not be started.
    Worker(io::Error),
    /// Work could not be scheduled on the UI event loop.
    EventLoop(slint::EventLoopError),
    /// The URL opener reported this.
    OpenUrl(String),
    /// The player controls reported this.
    Player(String),
}

impl fmt::Display for MediaOpenError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => formatter.write_str("Media selection was cancelled"),
            Self::Rejected(message) => formatter.write_str(message),
            Self::Engine(error) => error.fmt(formatter),
            Self::Window(error) => error.fmt(formatter),
            Self::Preferences(error) | Self::Worker(error) => error.fmt(formatter),
            Self::StreamAddress(error) => error.fmt(formatter),
            Self::Discovery(error) => error.fmt(formatter),
            Self::ShortcutRead(error) => {
                write!(formatter, "Could not read the internet shortcut: {error}")
            }
            Self::Lut(error) => error.fmt(formatter),
            Self::EventLoop(error) => error.fmt(formatter),
            Self::OpenUrl(detail) | Self::Player(detail) => formatter.write_str(detail),
        }
    }
}

impl std::error::Error for MediaOpenError {}

impl From<riina_mpv::EngineError> for MediaOpenError {
    fn from(error: riina_mpv::EngineError) -> Self {
        Self::Engine(error)
    }
}

impl From<slint::PlatformError> for MediaOpenError {
    fn from(error: slint::PlatformError) -> Self {
        Self::Window(error)
    }
}

impl From<&'static str> for MediaOpenError {
    fn from(message: &'static str) -> Self {
        Self::Rejected(message)
    }
}

/// Temporary bridge for callers outside media opening that still report text.
impl From<MediaOpenError> for String {
    fn from(error: MediaOpenError) -> Self {
        error.to_string()
    }
}
