//! Errors reported by the auxiliary windows.

use std::fmt;

/// Why an auxiliary window could not open or apply an action.
#[derive(Debug)]
pub(crate) enum WindowError {
    /// A fixed sentence explaining why the action stopped.
    Rejected(&'static str),
    /// The window could not be created or shown.
    Window(slint::PlatformError),
    /// The player refused the command.
    Engine(riina_mpv::EngineError),
    /// The media could not be opened.
    Media(crate::media_open::MediaOpenError),
    /// The preferences file refused the change.
    Store(crate::preference_store::PreferenceStoreError),
    /// A part that reports text failed; the text is its message.
    Message(String),
}

impl WindowError {
    /// Report a cause by its text.
    pub(crate) fn message(cause: impl fmt::Display) -> Self {
        Self::Message(cause.to_string())
    }
}

impl fmt::Display for WindowError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(message) => formatter.write_str(message),
            Self::Window(error) => error.fmt(formatter),
            Self::Engine(error) => error.fmt(formatter),
            Self::Store(error) => error.fmt(formatter),
            Self::Media(error) => error.fmt(formatter),
            Self::Message(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for WindowError {}

impl From<&'static str> for WindowError {
    fn from(message: &'static str) -> Self {
        Self::Rejected(message)
    }
}

impl From<String> for WindowError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<slint::PlatformError> for WindowError {
    fn from(error: slint::PlatformError) -> Self {
        Self::Window(error)
    }
}

impl From<riina_mpv::EngineError> for WindowError {
    fn from(error: riina_mpv::EngineError) -> Self {
        Self::Engine(error)
    }
}

impl From<crate::preference_store::PreferenceStoreError> for WindowError {
    fn from(error: crate::preference_store::PreferenceStoreError) -> Self {
        Self::Store(error)
    }
}

impl From<crate::media_open::MediaOpenError> for WindowError {
    fn from(error: crate::media_open::MediaOpenError) -> Self {
        Self::Media(error)
    }
}

impl From<crate::playback_history_store::HistoryStoreError> for WindowError {
    fn from(error: crate::playback_history_store::HistoryStoreError) -> Self {
        Self::Message(error.to_string())
    }
}

impl From<WindowError> for crate::playback_history::HistoryClearError {
    fn from(error: WindowError) -> Self {
        Self::Message(error.to_string())
    }
}

impl From<WindowError> for String {
    fn from(error: WindowError) -> Self {
        error.to_string()
    }
}
