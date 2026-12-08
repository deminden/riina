//! Errors from recording, saving and clearing recent files.

use std::fmt;

/// Why Open Recent or its system and plugin mirrors could not be updated.
#[derive(Debug)]
pub(crate) enum RecentActivityError {
    /// An operation failed; the text names it before its cause.
    Failed {
        operation: &'static str,
        detail: String,
    },
    /// The preferences file refused the change; the text is its cause.
    Store(crate::preference_store::PreferenceStoreError),
    /// Playback history could not pass the recent files to plugins.
    History(crate::playback_history_window::PluginSyncError),
}

impl RecentActivityError {
    /// Report a failed `operation` with the cause that follows it.
    pub(crate) fn failed<E: fmt::Display>(operation: &'static str) -> impl FnOnce(E) -> Self {
        move |cause| Self::Failed {
            operation,
            detail: cause.to_string(),
        }
    }
}

impl fmt::Display for RecentActivityError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed { operation, detail } => write!(formatter, "{operation}: {detail}"),
            Self::Store(error) => error.fmt(formatter),
            Self::History(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for RecentActivityError {}

impl From<crate::preference_store::PreferenceStoreError> for RecentActivityError {
    fn from(error: crate::preference_store::PreferenceStoreError) -> Self {
        Self::Store(error)
    }
}

impl From<RecentActivityError> for String {
    fn from(error: RecentActivityError) -> Self {
        error.to_string()
    }
}
