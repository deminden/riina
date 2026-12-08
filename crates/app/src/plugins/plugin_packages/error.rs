//! Failures while installing, updating or removing plugin packages.
//! `Display` is the text the Plugins settings page shows.
use std::{fmt, path::PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PluginPackageError {
    /// The archive is not a readable zip file.
    InvalidArchive(String),
    /// An archive entry would leave the staging directory.
    UnsafePath(String),
    /// An archive entry is a symbolic link.
    Symlink(String),
    /// An archive entry ended before its declared size.
    Truncated(String),
    /// An archive entry could not be created in the staging directory.
    Unwritable(String),
    /// The package manifest is missing or invalid.
    Manifest(String),
    /// A plugin with this identifier is installed and not being updated.
    AlreadyInstalled(String),
    /// Another installation holds the package lock.
    Busy(String),
    /// The request breaks a rule of the installer.
    Rejected(&'static str),
    /// A file-system step failed; the text is the operating system's.
    Io(String),
    /// The repository text is not a GitHub repository.
    InvalidRepository,
    /// GitHub did not deliver the package archive.
    DownloadFailed(String),
    /// The plugin's version metadata on GitHub is not valid.
    InvalidVersionMetadata(String),
    /// Neither the release package nor the source archive could be staged.
    SourceUnavailable(Box<PluginPackageError>),
    /// GitHub catalogue data could not be parsed.
    InvalidCatalog { what: &'static str, detail: String },
    /// The GitHub API refused or failed the request; the text explains it.
    Service(String),
    /// A named step failed.
    Failed {
        operation: &'static str,
        detail: String,
    },
    /// A step on a particular package directory failed.
    FailedAt {
        operation: &'static str,
        path: PathBuf,
        detail: String,
    },
    /// Installing failed and the previous package could not be put back.
    RestoreAfterInstall {
        install: String,
        backup: PathBuf,
        restore: String,
    },
    /// The uninstalled package cannot return because its location is taken.
    Occupied(PathBuf),
    /// The parked package directory was replaced during removal.
    RemovalFolderChanged(PathBuf),
}

impl PluginPackageError {
    pub(crate) fn io(error: impl fmt::Display) -> Self {
        Self::Io(error.to_string())
    }

    pub(crate) fn manifest(error: impl fmt::Display) -> Self {
        Self::Manifest(error.to_string())
    }

    pub(crate) fn failed<E: fmt::Display>(operation: &'static str) -> impl FnOnce(E) -> Self {
        move |error| Self::Failed {
            operation,
            detail: error.to_string(),
        }
    }

    pub(crate) fn failed_at<E: fmt::Display>(
        operation: &'static str,
        path: &std::path::Path,
    ) -> impl FnOnce(E) -> Self {
        let path = path.to_owned();
        move |error| Self::FailedAt {
            operation,
            path,
            detail: error.to_string(),
        }
    }
}

impl fmt::Display for PluginPackageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidArchive(detail) => write!(formatter, "Invalid plugin archive: {detail}"),
            Self::UnsafePath(name) => write!(formatter, "Unsafe path in plugin archive: {name}"),
            Self::Symlink(name) => {
                write!(formatter, "Plugin archive may not contain symlinks: {name}")
            }
            Self::Truncated(name) => write!(formatter, "Plugin archive entry {name} was truncated"),
            Self::Unwritable(detail) => {
                write!(formatter, "Duplicate or unwritable plugin entry: {detail}")
            }
            Self::AlreadyInstalled(identifier) => write!(
                formatter,
                "A plugin with identifier {identifier} is already installed"
            ),
            Self::Busy(detail) => write!(
                formatter,
                "Another plugin package change is in progress: {detail}"
            ),
            Self::Manifest(detail) | Self::Io(detail) => formatter.write_str(detail),
            Self::InvalidRepository => formatter.write_str(
                "Enter a GitHub repository as owner/repo or https://github.com/owner/repo.",
            ),
            Self::DownloadFailed(detail) => write!(formatter, "GitHub download failed: {detail}"),
            Self::InvalidVersionMetadata(detail) => {
                write!(formatter, "Invalid plugin version metadata: {detail}")
            }
            Self::SourceUnavailable(source) => write!(
                formatter,
                "GitHub release package failed and source archive was unavailable: {source}"
            ),
            Self::Rejected(message) => formatter.write_str(message),
            Self::InvalidCatalog { what, detail } => write!(formatter, "Invalid {what}: {detail}"),
            Self::Service(message) => formatter.write_str(message),
            Self::Failed { operation, detail } => {
                write!(formatter, "Could not {operation}: {detail}")
            }
            Self::FailedAt {
                operation,
                path,
                detail,
            } => write!(
                formatter,
                "Could not {operation} {}: {detail}",
                path.display()
            ),
            Self::RestoreAfterInstall {
                install,
                backup,
                restore,
            } => write!(
                formatter,
                "Could not install the plugin: {install}. The previous package remains at {}. \
                 Restore failed: {restore}",
                backup.display()
            ),
            Self::Occupied(path) => write!(
                formatter,
                "The original location is occupied. Package saved at {}",
                path.display()
            ),
            Self::RemovalFolderChanged(path) => {
                write!(formatter, "The removal folder changed: {}", path.display())
            }
        }
    }
}

impl std::error::Error for PluginPackageError {}

/// Settings code that still reports failures as text uses the same message.
impl From<PluginPackageError> for String {
    fn from(error: PluginPackageError) -> Self {
        error.to_string()
    }
}
