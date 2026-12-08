//! Why a release check could not produce a result.
use std::fmt;

/// A failed release check; shown in the Updates window as its text.
#[derive(Debug)]
pub(super) enum UpdateCheckError {
    /// The installed version string is not semantic.
    Version(semver::Error),
    /// The release request failed; the text names the provider and cause.
    Request(String),
    /// The release response could not be read.
    Read(ureq::Error),
    /// The response was not a release listing.
    InvalidData,
    /// The listing had no release for the selected channel.
    NoSupportedRelease,
    /// The background check could not start.
    Worker(std::io::Error),
    /// The result could not be awaited on the UI thread.
    EventLoop(slint::EventLoopError),
    /// The background check ended without a result.
    EndedEarly,
    /// A caller-supplied message.
    Message(&'static str),
}

impl fmt::Display for UpdateCheckError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Version(error) => error.fmt(formatter),
            Self::Request(message) => formatter.write_str(message),
            Self::Read(error) => write!(formatter, "Could not read release information: {error}"),
            Self::InvalidData => {
                formatter.write_str("GitHub returned invalid release information.")
            }
            Self::NoSupportedRelease => {
                formatter.write_str("GitHub did not return a supported release for this channel.")
            }
            Self::Worker(error) => error.fmt(formatter),
            Self::EventLoop(error) => error.fmt(formatter),
            Self::EndedEarly => formatter.write_str("The update check ended early."),
            Self::Message(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for UpdateCheckError {}

impl From<&'static str> for UpdateCheckError {
    fn from(message: &'static str) -> Self {
        Self::Message(message)
    }
}
