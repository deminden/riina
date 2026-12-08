//! Errors from playlist and track selection actions in the player.

use std::fmt;

/// Why a playlist or track selection action could not run.
#[derive(Debug)]
pub(crate) enum SelectionActionError {
    /// A fixed sentence naming the problem.
    Rejected(&'static str),
    /// A row token was not a valid item number.
    Token(std::num::ParseIntError),
    /// The playlist edit could not be queued.
    Edit(crate::player::playlist_edits::PlaylistEditError),
}

impl fmt::Display for SelectionActionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(message) => formatter.write_str(message),
            Self::Token(error) => error.fmt(formatter),
            Self::Edit(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for SelectionActionError {}

impl From<&'static str> for SelectionActionError {
    fn from(message: &'static str) -> Self {
        Self::Rejected(message)
    }
}

impl From<std::num::ParseIntError> for SelectionActionError {
    fn from(error: std::num::ParseIntError) -> Self {
        Self::Token(error)
    }
}

impl From<crate::player::playlist_edits::PlaylistEditError> for SelectionActionError {
    fn from(error: crate::player::playlist_edits::PlaylistEditError) -> Self {
        Self::Edit(error)
    }
}

impl From<SelectionActionError> for String {
    fn from(error: SelectionActionError) -> Self {
        error.to_string()
    }
}
