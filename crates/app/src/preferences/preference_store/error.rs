//! Errors from reading, changing and writing the preferences file.

use std::{fmt, io};

/// Why a preference change could not be committed. The text is that of the cause.
#[derive(Debug)]
pub(crate) enum PreferenceStoreError {
    /// The preferences folder or its lock file could not be prepared or locked.
    Lock(io::Error),
    /// The preferences file could not be read.
    Read(io::Error),
    /// The preferences file is not UTF-8.
    Encoding(std::str::Utf8Error),
    /// The preferences on disk or the edited preferences are invalid.
    Invalid(riina_core::PreferenceError),
    /// The preferences could not be converted to or from JSON.
    Json(serde_json::Error),
    /// The preferences file could not be written.
    Write(io::Error),
    /// The requested change refused to apply.
    Change(String),
}

impl fmt::Display for PreferenceStoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lock(error) | Self::Read(error) | Self::Write(error) => error.fmt(formatter),
            Self::Encoding(error) => error.fmt(formatter),
            Self::Invalid(error) => error.fmt(formatter),
            Self::Json(error) => error.fmt(formatter),
            Self::Change(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for PreferenceStoreError {}

impl From<serde_json::Error> for PreferenceStoreError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl From<riina_core::PreferenceError> for PreferenceStoreError {
    fn from(error: riina_core::PreferenceError) -> Self {
        Self::Invalid(error)
    }
}

impl From<String> for PreferenceStoreError {
    fn from(message: String) -> Self {
        Self::Change(message)
    }
}

impl From<PreferenceStoreError> for String {
    fn from(error: PreferenceStoreError) -> Self {
        error.to_string()
    }
}
