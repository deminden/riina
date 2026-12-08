//! Failures of the plugin hosts, with the text the host has always shown for them.
use crate::{plugin_runtime::PluginRuntimeError, plugins::plugin_state::PluginStateError};
use std::fmt;

#[derive(Debug)]
pub(crate) enum PluginHostError {
    /// A host command queue is full.
    Busy,
    /// The host worker has stopped.
    Stopped,
    /// A player host's command queue is full.
    PlayerHostBusy,
    GlobalBusy,
    GlobalStopped,
    /// A fixed sentence that says why the request was refused.
    Rejected(&'static str),
    /// An operation failed; shown as `operation: detail`.
    Failed {
        operation: &'static str,
        detail: String,
    },
    Updating(String),
    UnsupportedCapabilities(String),
    UnavailableCapabilities(String),
    GlobalStart {
        name: String,
        source: PluginRuntimeError,
    },
    PlayerStart {
        name: String,
        source: PluginRuntimeError,
    },
    PlayerLimit(String),
    Runtime(PluginRuntimeError),
    State(PluginStateError),
}

impl PluginHostError {
    /// Wrap a failure with the operation that hit it.
    pub(crate) fn failed<E: fmt::Display>(operation: &'static str) -> impl FnOnce(E) -> Self {
        move |error| Self::Failed {
            operation,
            detail: error.to_string(),
        }
    }

    /// The error for a host command queue that is full or whose worker has stopped.
    pub(crate) fn command<T>(error: std::sync::mpsc::TrySendError<T>) -> Self {
        match error {
            std::sync::mpsc::TrySendError::Full(_) => Self::Busy,
            std::sync::mpsc::TrySendError::Disconnected(_) => Self::Stopped,
        }
    }
}

impl fmt::Display for PluginHostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => formatter.write_str("Plugin host is busy"),
            Self::Stopped => formatter.write_str("Plugin host has stopped"),
            Self::PlayerHostBusy => formatter.write_str("A player plugin host is busy"),
            Self::GlobalBusy => formatter.write_str("Global plugin host is busy"),
            Self::GlobalStopped => formatter.write_str("Global plugin host has stopped"),
            Self::Rejected(message) => formatter.write_str(message),
            Self::Failed { operation, detail } => write!(formatter, "{operation}: {detail}"),
            Self::Updating(name) => write!(formatter, "{name} is being updated"),
            Self::UnsupportedCapabilities(name) => {
                write!(formatter, "{name} requests unavailable plugin capabilities")
            }
            Self::UnavailableCapabilities(name) => write!(
                formatter,
                "{name} is enabled, but requests plugin capabilities that are unavailable"
            ),
            Self::GlobalStart { name, source } => {
                write!(formatter, "Could not start global {name}: {source}")
            }
            Self::PlayerStart { name, source } => {
                write!(formatter, "Could not start {name}: {source}")
            }
            Self::PlayerLimit(name) => write!(formatter, "{name} reached the plugin player limit"),
            Self::Runtime(error) => error.fmt(formatter),
            Self::State(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for PluginHostError {}

impl From<PluginRuntimeError> for PluginHostError {
    fn from(error: PluginRuntimeError) -> Self {
        Self::Runtime(error)
    }
}

impl From<PluginStateError> for PluginHostError {
    fn from(error: PluginStateError) -> Self {
        Self::State(error)
    }
}

/// Temporary bridge for the untyped Settings plugin code and player glue.
impl From<PluginHostError> for String {
    fn from(error: PluginHostError) -> Self {
        error.to_string()
    }
}
