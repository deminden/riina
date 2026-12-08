//! Failures of the package preference store, with the text plugins have always seen.
use std::{fmt, io};

#[derive(Debug)]
pub(crate) enum PluginPreferenceError {
    /// A file-system operation failed; shown as the operating system reports it.
    Io(io::Error),
    /// Another thread panicked while holding the store.
    Poisoned(String),
    /// A value could not be encoded.
    Encode(serde_json::Error),
    /// The saved JSON file could not be parsed.
    Read(serde_json::Error),
    /// Another process holds the preference lock.
    Locked(String),
    /// The values would exceed the 1 MiB limit.
    TooLarge,
    NoParentDirectory,
    SharedDirectory,
    NotRegularFile,
    /// The legacy IINA property list could not be parsed.
    LegacyRead(String),
    /// The legacy IINA property list holds something JSON cannot represent.
    LegacyUnsupported(&'static str),
    /// The platform could not save the preference file.
    Save(io::Error),
}

impl fmt::Display for PluginPreferenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) | Self::Save(error) => error.fmt(formatter),
            Self::Poisoned(detail) => formatter.write_str(detail),
            Self::Encode(error) => error.fmt(formatter),
            Self::Read(error) => write!(formatter, "Could not read plugin preferences: {error}"),
            Self::Locked(detail) => {
                write!(formatter, "Could not lock plugin preferences: {detail}")
            }
            Self::TooLarge => formatter.write_str("Plugin preferences exceed 1 MiB"),
            Self::NoParentDirectory => {
                formatter.write_str("Plugin preferences have no parent directory")
            }
            Self::SharedDirectory => {
                formatter.write_str("Plugin preferences must use their own directory")
            }
            Self::NotRegularFile => {
                formatter.write_str("Plugin preferences must use a regular file")
            }
            Self::LegacyRead(detail) => {
                write!(
                    formatter,
                    "Could not read IINA plugin preferences: {detail}"
                )
            }
            Self::LegacyUnsupported(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for PluginPreferenceError {}

impl<T> From<std::sync::PoisonError<T>> for PluginPreferenceError {
    fn from(error: std::sync::PoisonError<T>) -> Self {
        Self::Poisoned(error.to_string())
    }
}

/// Temporary bridge for the untyped plugin settings window; removed when
/// platform services return `PlatformError`.
impl From<PluginPreferenceError> for String {
    fn from(error: PluginPreferenceError) -> Self {
        error.to_string()
    }
}
