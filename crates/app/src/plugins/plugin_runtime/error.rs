//! Failures of a plugin realm, with the text the host has always shown for them.
use super::preferences_store::PluginPreferenceError;
use crate::plugin_files::PluginFileError;
use riina_core::media_reference::NetworkUrlError;
use std::{fmt, io, path::PathBuf};

/// Which bounded queue refused a delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RuntimeQueue {
    Message,
    Event,
}

#[derive(Debug)]
pub(crate) enum PluginRuntimeError {
    QueueBusy(RuntimeQueue),
    Stopped,
    /// Input the runtime refuses, described by a fixed sentence.
    Rejected(&'static str),
    InvalidJson {
        subject: &'static str,
        detail: String,
    },
    /// An operation failed; shown as `operation: detail`.
    Failed {
        operation: &'static str,
        detail: String,
    },
    /// Shared state was left poisoned by a panic; the sentence names it.
    Poisoned(&'static str),
    /// A file-system operation failed; shown as the operating system reports it.
    Io(io::Error),
    PermissionNotGranted(String),
    UnknownPermission(String),
    EntryUnavailable {
        entry: PathBuf,
        source: Box<Self>,
    },
    OutsidePackage(PathBuf),
    ReadFile {
        label: &'static str,
        source: io::Error,
    },
    FileTooLarge(&'static str),
    EventName(String),
    Initialization {
        plugin: String,
        detail: String,
    },
    /// JavaScript reported this while evaluating package code.
    Script(String),
    Preferences(PluginPreferenceError),
    File(PluginFileError),
    NetworkUrl(NetworkUrlError),
    /// A plugin mpv command the shared command layer refused.
    Command(riina_core::CommandError),
    /// `mpv.command` was called with arguments its command does not take.
    UnexpectedArguments(String),
    /// `mpv.command` asked for a resource command without file-system access.
    FileAccessRequired(String),
    Surface(riina_core::plugin::PluginSurfaceError),
    Menu(riina_core::plugin_menu::PluginMenuError),
    /// A JSON reply could not be decoded; shown as serde reports it.
    Json(serde_json::Error),
    /// `mpv.set` named a property that needs a permission the plugin lacks.
    PropertyPermission {
        property: String,
        permission: &'static str,
    },
    /// `mpv.set` named a property outside the plugin property capabilities.
    PropertyOutsideCapabilities(String),
    Http(crate::plugin_http::PluginHttpError),
}

impl PluginRuntimeError {
    /// Wrap a failure with the operation that hit it.
    pub(crate) fn failed<E: fmt::Display>(operation: &'static str) -> impl FnOnce(E) -> Self {
        move |error| Self::Failed {
            operation,
            detail: error.to_string(),
        }
    }

    /// The error for a bounded queue that is full or whose worker has stopped.
    pub(crate) fn queue<T>(
        queue: RuntimeQueue,
    ) -> impl FnOnce(std::sync::mpsc::TrySendError<T>) -> Self {
        move |error| match error {
            std::sync::mpsc::TrySendError::Full(_) => Self::QueueBusy(queue),
            std::sync::mpsc::TrySendError::Disconnected(_) => Self::Stopped,
        }
    }
}

impl fmt::Display for PluginRuntimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::QueueBusy(RuntimeQueue::Message) => {
                formatter.write_str("Plugin message queue is busy")
            }
            Self::QueueBusy(RuntimeQueue::Event) => {
                formatter.write_str("Plugin event queue is busy")
            }
            Self::Stopped => formatter.write_str("Plugin session has stopped"),
            Self::Rejected(message) | Self::Poisoned(message) => formatter.write_str(message),
            Self::InvalidJson { subject, detail } => {
                write!(formatter, "{subject} is not valid JSON: {detail}")
            }
            Self::Failed { operation, detail } => write!(formatter, "{operation}: {detail}"),
            Self::Io(error) => error.fmt(formatter),
            Self::PermissionNotGranted(permission) => {
                write!(
                    formatter,
                    "Plugin permission {permission} has not been granted"
                )
            }
            Self::UnknownPermission(permission) => {
                write!(formatter, "Unknown plugin permission {permission}")
            }
            Self::EntryUnavailable { entry, source } => {
                write!(
                    formatter,
                    "Could not open plugin entry {}: {source}",
                    entry.display()
                )
            }
            Self::OutsidePackage(entry) => write!(
                formatter,
                "Plugin entry {} must be a file inside its package",
                entry.display()
            ),
            Self::ReadFile { label, source } => {
                write!(formatter, "Could not read {label}: {source}")
            }
            Self::FileTooLarge(label) => write!(formatter, "{label} exceeds the 1 MiB file limit"),
            Self::EventName(name) => write!(formatter, "Incorrect event name syntax: \"{name}\""),
            Self::Initialization { plugin, detail } => {
                write!(formatter, "Plugin {plugin} failed to initialize: {detail}")
            }
            Self::Script(detail) => formatter.write_str(detail),
            Self::Preferences(error) => error.fmt(formatter),
            Self::File(error) => error.fmt(formatter),
            Self::NetworkUrl(error) => error.fmt(formatter),
            Self::Command(error) => error.fmt(formatter),
            Self::Surface(error) => error.fmt(formatter),
            Self::Menu(error) => error.fmt(formatter),
            Self::Json(error) => error.fmt(formatter),
            Self::PropertyPermission {
                property,
                permission,
            } => write!(
                formatter,
                "mpv.set: {property} requires the {permission} permission"
            ),
            Self::Http(error) => error.fmt(formatter),
            Self::PropertyOutsideCapabilities(property) => write!(
                formatter,
                "mpv.set: {property} is outside the plugin property capabilities"
            ),
            Self::UnexpectedArguments(name) => {
                write!(formatter, "mpv.command: unexpected arguments for {name}")
            }
            Self::FileAccessRequired(name) => {
                write!(
                    formatter,
                    "mpv.command: {name} requires the file-system permission"
                )
            }
        }
    }
}

impl std::error::Error for PluginRuntimeError {}

impl From<crate::plugin_http::PluginHttpError> for PluginRuntimeError {
    fn from(error: crate::plugin_http::PluginHttpError) -> Self {
        Self::Http(error)
    }
}

impl From<rquickjs::Error> for PluginRuntimeError {
    fn from(error: rquickjs::Error) -> Self {
        Self::Script(error.to_string())
    }
}

impl From<PluginFileError> for PluginRuntimeError {
    fn from(error: PluginFileError) -> Self {
        Self::File(error)
    }
}

impl From<PluginPreferenceError> for PluginRuntimeError {
    fn from(error: PluginPreferenceError) -> Self {
        Self::Preferences(error)
    }
}
