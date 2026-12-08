//! Permission-aware plugin paths with private data and temporary directories.

mod context;
mod encoding;
mod error;
pub(crate) use error::PluginFileError;

pub(crate) use context::{
    PlayerEvent, PluginPlayerFileContext, PluginPlaylist, WindowModes, WindowProperties,
};
use encoding::decode_text;
use serde::Serialize;
use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
};

const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;
const MAX_DOWNLOAD_BYTES: usize = 64 * 1024 * 1024;
const MAX_LIST_ENTRIES: usize = 4096;

pub(crate) struct PluginFileHandle {
    file: File,
    writable: bool,
}

impl PluginFileHandle {
    pub(crate) fn offset(&mut self) -> Result<u64, PluginFileError> {
        self.file
            .stream_position()
            .map_err(|error| PluginFileError::failed("read file offset", error))
    }

    pub(crate) fn seek_to(&mut self, offset: u64) -> Result<(), PluginFileError> {
        self.file
            .seek(SeekFrom::Start(offset))
            .map(|_| ())
            .map_err(|error| PluginFileError::failed("seek in file", error))
    }

    pub(crate) fn seek_to_end(&mut self) -> Result<(), PluginFileError> {
        self.file
            .seek(SeekFrom::End(0))
            .map(|_| ())
            .map_err(|error| PluginFileError::failed("seek to file end", error))
    }

    pub(crate) fn read(&mut self, length: usize) -> Result<Vec<u8>, PluginFileError> {
        if length > MAX_FILE_BYTES {
            return Err(PluginFileError::TooLarge(
                "Handle reads are limited to 4 MiB per call",
            ));
        }
        let mut bytes = vec![0; length];
        let count = self
            .file
            .read(&mut bytes)
            .map_err(|error| PluginFileError::failed("read file", error))?;
        bytes.truncate(count);
        Ok(bytes)
    }

    pub(crate) fn read_to_end(&mut self) -> Result<Vec<u8>, PluginFileError> {
        let mut bytes = Vec::new();
        (&mut self.file)
            .take((MAX_FILE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|error| PluginFileError::failed("read file", error))?;
        if bytes.len() > MAX_FILE_BYTES {
            return Err(PluginFileError::TooLarge(
                "Handle read-to-end is limited to 4 MiB",
            ));
        }
        Ok(bytes)
    }

    pub(crate) fn write(&mut self, bytes: &[u8]) -> Result<(), PluginFileError> {
        if !self.writable {
            return Err(PluginFileError::Rejected(
                "File handle is not open for writing",
            ));
        }
        if bytes.len() > MAX_FILE_BYTES {
            return Err(PluginFileError::TooLarge(
                "Handle writes are limited to 4 MiB per call",
            ));
        }
        self.file
            .write_all(bytes)
            .map_err(|error| PluginFileError::failed("write file", error))
    }
}

#[derive(Clone)]
pub(crate) struct PluginFiles {
    data_root: PathBuf,
    temp_root: PathBuf,
    player_context: Arc<Mutex<PluginPlayerFileContext>>,
    #[cfg(test)]
    _test_directory: Option<Arc<riina_test_support::TempDir>>,
}

#[derive(Serialize)]
struct DirectoryEntry {
    filename: String,
    path: String,
    #[serde(rename = "isDir")]
    is_dir: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PathAccess {
    Read,
    Write,
    RemoveEntry,
    NewEntry,
}

impl PluginFiles {
    pub(super) fn storage_identity(&self) -> Option<&str> {
        self.data_root.file_name()?.to_str()
    }

    pub(crate) fn for_package(package_root: &Path, identifier: &str) -> Self {
        let plugins_root = package_root.parent().unwrap_or(package_root);
        let identifier = safe_identifier(identifier);
        Self {
            data_root: plugins_root.join(".data").join(&identifier),
            temp_root: std::env::temp_dir().join(format!("riina-{identifier}")),
            player_context: Arc::new(Mutex::new(PluginPlayerFileContext::default())),
            #[cfg(test)]
            _test_directory: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn temporary(identifier: &str) -> Self {
        let root = Arc::new(riina_test_support::TempDir::new("plugin-storage").unwrap());
        let identifier = safe_identifier(identifier);
        Self {
            data_root: root.path().join(".data").join(&identifier),
            temp_root: root.path().join(".tmp").join(identifier),
            player_context: Arc::new(Mutex::new(PluginPlayerFileContext::default())),
            _test_directory: Some(root),
        }
    }

    pub(crate) fn set_player_context(&self, context: PluginPlayerFileContext) {
        // File permissions depend on this context. Keep a poisoned scope
        // unavailable rather than authorizing requests through a partial update.
        if let Ok(mut current) = self.player_context.lock() {
            *current = context;
        }
    }

    pub(crate) fn is_media_generation(&self, generation: u64) -> bool {
        self.media_generation() == Some(generation)
    }

    pub(crate) fn media_generation(&self) -> Option<u64> {
        self.player_context
            .lock()
            .ok()
            .map(|context| context.media_generation())
    }

    pub(crate) fn core_status_property(
        &self,
        name: &str,
    ) -> Result<Option<serde_json::Value>, PluginFileError> {
        let context = self
            .player_context
            .lock()
            .map_err(|_| PluginFileError::ContextPoisoned)?;
        Ok(context.core_properties.get(name).cloned())
    }

    pub(crate) fn core_chapters(&self) -> Result<Vec<serde_json::Value>, PluginFileError> {
        self.player_context
            .lock()
            .map(|context| context.chapters.clone())
            .map_err(|_| PluginFileError::ContextPoisoned)
    }

    pub(crate) fn playlist(&self) -> Result<PluginPlaylist, PluginFileError> {
        self.player_context
            .lock()
            .map(|context| context.playlist.clone())
            .map_err(|_| PluginFileError::ContextPoisoned)
    }

    pub(crate) fn core_recent_documents(&self) -> Result<Vec<serde_json::Value>, PluginFileError> {
        self.player_context
            .lock()
            .map(|context| context.recent_documents.clone())
            .map_err(|_| PluginFileError::ContextPoisoned)
    }

    pub(crate) fn core_playback_history(&self) -> Result<Vec<serde_json::Value>, PluginFileError> {
        self.player_context
            .lock()
            .map(|context| context.playback_history.clone())
            .map_err(|_| PluginFileError::ContextPoisoned)
    }

    pub(crate) fn core_version(&self) -> Result<serde_json::Value, PluginFileError> {
        self.player_context
            .lock()
            .map(|context| context.core_version.clone())
            .map_err(|_| PluginFileError::ContextPoisoned)
    }

    pub(crate) fn core_window_property(
        &self,
        name: &str,
    ) -> Result<Option<serde_json::Value>, PluginFileError> {
        let context = self
            .player_context
            .lock()
            .map_err(|_| PluginFileError::ContextPoisoned)?;
        Ok(context
            .window_modes
            .property(name)
            .or_else(|| context.core_window_properties.values.get(name).cloned()))
    }

    pub(crate) fn player_window_loaded(&self) -> Result<bool, PluginFileError> {
        self.player_context
            .lock()
            .map(|context| context.core_window_properties.loaded())
            .map_err(|_| PluginFileError::ContextPoisoned)
    }

    pub(crate) fn exists(
        &self,
        path: &str,
        file_system_granted: bool,
    ) -> Result<bool, PluginFileError> {
        let Some(path) = self.resolve(path, file_system_granted, false)? else {
            return Ok(false);
        };
        Ok(path.exists())
    }

    pub(crate) fn open_handle(
        &self,
        path: &str,
        mode: &str,
        file_system_granted: bool,
    ) -> Result<PluginFileHandle, PluginFileError> {
        let writable = match mode {
            "read" => false,
            "write" => true,
            _ => {
                return Err(PluginFileError::Rejected(
                    "File handle mode must be \"read\" or \"write\"",
                ));
            }
        };
        let path = self
            .resolve(path, file_system_granted, writable)?
            .ok_or(PluginFileError::NotFound("File does not exist"))?;
        if !path.is_file() {
            return Err(PluginFileError::Rejected("Path is not a regular file"));
        }
        let file = OpenOptions::new()
            .read(!writable)
            .write(writable)
            .open(path)
            .map_err(|error| PluginFileError::failed("open file handle", error))?;
        Ok(PluginFileHandle { file, writable })
    }

    pub(crate) fn existing_path(
        &self,
        path: &str,
        file_system_granted: bool,
    ) -> Result<PathBuf, PluginFileError> {
        self.resolve(path, file_system_granted, false)?
            .ok_or(PluginFileError::NotFound("File does not exist"))
    }

    pub(crate) fn read_text(
        &self,
        path: &str,
        options: &str,
        file_system_granted: bool,
    ) -> Result<String, PluginFileError> {
        let options: serde_json::Value = serde_json::from_str(options)
            .map_err(|error| PluginFileError::InvalidOptions(error.to_string()))?;
        let encoding = options
            .get("encoding")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("utf8");
        let path = self
            .resolve(path, file_system_granted, false)?
            .ok_or(PluginFileError::NotFound("File does not exist"))?;
        let file = File::open(path).map_err(|error| PluginFileError::failed("read file", error))?;
        let metadata = file
            .metadata()
            .map_err(|error| PluginFileError::failed("inspect file", error))?;
        if !metadata.is_file() {
            return Err(PluginFileError::Rejected("Path is not a regular file"));
        }
        if metadata.len() > MAX_FILE_BYTES as u64 {
            return Err(PluginFileError::TooLarge(
                "File exceeds the 4 MiB read limit",
            ));
        }
        // A file can grow after metadata is read. Bound the actual read as well.
        let mut bytes = Vec::new();
        file.take((MAX_FILE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|error| PluginFileError::failed("read file", error))?;
        if bytes.len() > MAX_FILE_BYTES {
            return Err(PluginFileError::TooLarge(
                "File exceeds the 4 MiB read limit",
            ));
        }
        decode_text(&bytes, encoding).map_err(PluginFileError::Encoding)
    }

    pub(crate) fn write_text(
        &self,
        path: &str,
        content: &str,
        file_system_granted: bool,
    ) -> Result<(), PluginFileError> {
        if content.len() > MAX_FILE_BYTES {
            return Err(PluginFileError::TooLarge(
                "File content exceeds the 4 MiB write limit",
            ));
        }
        let path = self
            .resolve(path, file_system_granted, true)?
            .ok_or(PluginFileError::Rejected("File destination is invalid"))?;
        self.save_destination(&path, content.as_bytes())
    }

    pub(crate) fn write_download(
        &self,
        path: &str,
        content: &[u8],
        file_system_granted: bool,
    ) -> Result<(), PluginFileError> {
        if content.len() > MAX_DOWNLOAD_BYTES {
            return Err(PluginFileError::TooLarge(
                "Download exceeds the 64 MiB limit",
            ));
        }
        let path = self
            .resolve(path, file_system_granted, true)?
            .ok_or(PluginFileError::Rejected("Download destination is invalid"))?;
        self.save_destination(&path, content)
    }

    fn save_destination(&self, path: &Path, bytes: &[u8]) -> Result<(), PluginFileError> {
        let private = self.is_private_path(path)?;
        let parent = path
            .parent()
            .ok_or(PluginFileError::Rejected("File destination has no parent"))?;
        let mut staged = tempfile::Builder::new()
            .prefix(".riina-write-")
            .tempfile_in(parent)
            .map_err(|error| PluginFileError::failed("stage file contents", error))?;
        staged
            .write_all(bytes)
            .and_then(|()| staged.as_file().sync_all())
            .map_err(|error| PluginFileError::failed("write file contents", error))?;
        let result = if private {
            // Existing plugin readers keep their opened file when a new version is published.
            let pending = staged.into_temp_path();
            crate::platform::file_move::replace(&pending, path)
        } else {
            staged
                .persist_noclobber(path)
                .map(|_| ())
                .map_err(|failure| failure.error)
        };
        result.map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                PluginFileError::Rejected("Cannot overwrite a file outside plugin storage")
            } else {
                PluginFileError::failed("publish file destination", error)
            }
        })
    }

    pub(crate) fn move_path(
        &self,
        source: &str,
        destination: &str,
        file_system_granted: bool,
    ) -> Result<(), PluginFileError> {
        let source = self
            .resolve_with(source, file_system_granted, PathAccess::RemoveEntry)?
            .ok_or(PluginFileError::NotFound("Move source does not exist"))?;
        let destination = self
            .resolve_with(destination, file_system_granted, PathAccess::NewEntry)?
            .ok_or(PluginFileError::Rejected("Move destination is invalid"))?;
        if source == destination {
            return Err(PluginFileError::Rejected(
                "Move source and destination are the same path",
            ));
        }
        if source == self.canonical_root(&self.data_root)?
            || source == self.canonical_root(&self.temp_root)?
        {
            return Err(PluginFileError::Rejected(
                "Cannot move a plugin storage root",
            ));
        }
        crate::platform::file_move::move_new(&source, &destination).map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                PluginFileError::Rejected("Move destination already exists")
            } else {
                PluginFileError::failed("move file", error)
            }
        })
    }

    pub(crate) fn trash(
        &self,
        path: &str,
        file_system_granted: bool,
    ) -> Result<(), PluginFileError> {
        let path = self
            .resolve_with(path, file_system_granted, PathAccess::RemoveEntry)?
            .ok_or(PluginFileError::NotFound("File does not exist"))?;
        if path == self.canonical_root(&self.data_root)?
            || path == self.canonical_root(&self.temp_root)?
        {
            return Err(PluginFileError::Rejected(
                "Cannot trash a plugin storage root",
            ));
        }
        trash::delete(&path).map_err(|error| PluginFileError::failed("move file to Trash", error))
    }

    pub(crate) fn delete(&self, path: &str) -> Result<(), PluginFileError> {
        let path = self
            .resolve_with(path, false, PathAccess::RemoveEntry)?
            .ok_or(PluginFileError::NotFound("File does not exist"))?;
        if path == self.canonical_root(&self.data_root)?
            || path == self.canonical_root(&self.temp_root)?
        {
            return Err(PluginFileError::Rejected(
                "Cannot delete a plugin storage root",
            ));
        }
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| PluginFileError::failed("inspect file", error))?;
        if metadata.file_type().is_symlink() {
            return Err(PluginFileError::Rejected(
                "Cannot delete a symbolic link through the plugin file API",
            ));
        }
        if metadata.is_dir() {
            fs::remove_dir_all(path)
                .map_err(|error| PluginFileError::failed("delete directory", error))
        } else {
            fs::remove_file(path).map_err(|error| PluginFileError::failed("delete file", error))
        }
    }

    pub(crate) fn list(
        &self,
        path: &str,
        options: &str,
        file_system_granted: bool,
    ) -> Result<String, PluginFileError> {
        let options: serde_json::Value = serde_json::from_str(options)
            .map_err(|error| PluginFileError::InvalidOptions(error.to_string()))?;
        let include_subdirectories = options
            .get("includeSubDir")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let root = self
            .resolve(path, file_system_granted, false)?
            .ok_or(PluginFileError::NotFound("Directory does not exist"))?;
        if !root.is_dir() {
            return Err(PluginFileError::Rejected("Path is not a directory"));
        }

        let mut pending = VecDeque::from([root.clone()]);
        let mut entries = Vec::new();
        let mut visited = 0;
        while let Some(directory) = pending.pop_front() {
            for entry in fs::read_dir(&directory)
                .map_err(|error| PluginFileError::failed("list directory", error))?
            {
                let entry = entry
                    .map_err(|error| PluginFileError::failed("read directory entry", error))?;
                visited += 1;
                if visited > MAX_LIST_ENTRIES {
                    return Err(PluginFileError::TooLarge(
                        "Directory listing exceeds the 4096 entry limit",
                    ));
                }
                let entry_path = entry.path();
                let kind = entry
                    .file_type()
                    .map_err(|error| PluginFileError::failed("inspect directory entry", error))?;
                if kind.is_symlink() {
                    continue;
                }
                let is_dir = kind.is_dir();
                let relative = entry_path
                    .strip_prefix(&root)
                    .map_err(|error| PluginFileError::EscapedRoot(error.to_string()))?;
                let mut path = String::new();
                for component in relative.components() {
                    path.push('/');
                    path.push_str(&component.as_os_str().to_string_lossy());
                }
                entries.push(DirectoryEntry {
                    filename: entry.file_name().to_string_lossy().into_owned(),
                    path,
                    is_dir,
                });
                if is_dir && include_subdirectories {
                    pending.push_back(entry_path);
                }
            }
        }
        entries.sort_by(|left, right| left.path.cmp(&right.path));
        serde_json::to_string(&entries)
            .map_err(|error| PluginFileError::Encoding(error.to_string()))
    }

    pub(super) fn resolve(
        &self,
        value: &str,
        file_system_granted: bool,
        for_write: bool,
    ) -> Result<Option<PathBuf>, PluginFileError> {
        let access = if for_write {
            PathAccess::Write
        } else {
            PathAccess::Read
        };
        self.resolve_with(value, file_system_granted, access)
    }

    fn resolve_with(
        &self,
        value: &str,
        file_system_granted: bool,
        access: PathAccess,
    ) -> Result<Option<PathBuf>, PluginFileError> {
        if let Some(relative) = value.strip_prefix("@current/") {
            if !file_system_granted {
                return Err(PluginFileError::Rejected(
                    "The file-system permission is required for @current paths",
                ));
            }
            let context = self
                .player_context
                .lock()
                .map_err(|_| PluginFileError::ContextPoisoned)?;
            let directory = context
                .current_directory
                .as_ref()
                .ok_or(PluginFileError::NotFound("There is no current media file"))?;
            let path = directory.join(relative.trim_start_matches('/'));
            if !path.is_absolute() {
                return Err(PluginFileError::Rejected(
                    "The current media directory is unavailable",
                ));
            }
            return self.resolve_external(&path, access);
        }
        if let Some((alias, id)) = track_alias(value) {
            let context = self
                .player_context
                .lock()
                .map_err(|_| PluginFileError::ContextPoisoned)?;
            let path = context
                .external_tracks
                .get(&format!("{alias}/{id}"))
                .ok_or_else(|| PluginFileError::MissingTrack(format!("{alias}/{id}")))?;
            return self.resolve_external(path, access);
        }
        if let Some(relative) = value.strip_prefix("@data/") {
            return self.resolve_local(&self.data_root, relative, access);
        }
        if let Some(relative) = value.strip_prefix("@tmp/") {
            return self.resolve_local(&self.temp_root, relative, access);
        }
        if value == "@data" || value == "@tmp" {
            return Err(PluginFileError::Rejected(
                "Plugin paths must include a directory separator",
            ));
        }
        if !file_system_granted {
            return Err(PluginFileError::Rejected(
                "The file-system permission is required for absolute paths",
            ));
        }

        let expanded = if let Some(relative) = value.strip_prefix("~/") {
            dirs::home_dir()
                .ok_or(PluginFileError::Rejected(
                    "The home directory is unavailable",
                ))?
                .join(relative)
        } else {
            PathBuf::from(value)
        };
        if !expanded.is_absolute() {
            return Err(PluginFileError::Rejected(
                "File paths must be absolute or use @data/ and @tmp/",
            ));
        }
        self.resolve_external(&expanded, access)
    }

    fn resolve_local(
        &self,
        root: &Path,
        relative: &str,
        access: PathAccess,
    ) -> Result<Option<PathBuf>, PluginFileError> {
        let relative = normalize_private_relative(Path::new(relative.trim_start_matches('/')))?;
        let root = self.canonical_root(root)?;
        let candidate = root.join(relative);
        self.validate_containment(&candidate, &root, access)
    }

    fn resolve_external(
        &self,
        path: &Path,
        access: PathAccess,
    ) -> Result<Option<PathBuf>, PluginFileError> {
        self.validate_containment(path, Path::new(""), access)
    }

    fn validate_containment(
        &self,
        path: &Path,
        root: &Path,
        access: PathAccess,
    ) -> Result<Option<PathBuf>, PluginFileError> {
        if !root.as_os_str().is_empty()
            && fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
        {
            return Err(PluginFileError::Rejected(
                "Symbolic links are not supported in plugin storage",
            ));
        }
        if matches!(access, PathAccess::RemoveEntry | PathAccess::NewEntry) && path != root {
            // A move or Trash request acts on the named entry. Canonicalizing the
            // full path would instead move the target of an external symbolic link.
            let entry = Self::entry_in_canonical_parent(path, root)?;
            return if access == PathAccess::NewEntry {
                Ok(Some(entry))
            } else {
                match fs::symlink_metadata(&entry) {
                    Ok(_) => Ok(Some(entry)),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                    Err(error) => Err(PluginFileError::failed("inspect file", error)),
                }
            };
        }
        if path.exists() {
            let canonical = path
                .canonicalize()
                .map_err(|error| PluginFileError::failed("resolve file path", error))?;
            if !root.as_os_str().is_empty() && !canonical.starts_with(root) {
                return Err(PluginFileError::OutsideContainment(
                    "Plugin path resolves outside its storage directory",
                ));
            }
            return Ok(Some(canonical));
        }
        if access != PathAccess::Write {
            let mut ancestor = path;
            while !ancestor.exists() {
                let Some(parent) = ancestor.parent() else {
                    return Ok(None);
                };
                ancestor = parent;
            }
            let canonical_parent = ancestor
                .canonicalize()
                .map_err(|error| PluginFileError::failed("resolve file path", error))?;
            if !root.as_os_str().is_empty() && !canonical_parent.starts_with(root) {
                return Err(PluginFileError::OutsideContainment(
                    "Plugin path resolves outside its storage directory",
                ));
            }
            return Ok(None);
        }

        Self::entry_in_canonical_parent(path, root).map(Some)
    }

    fn entry_in_canonical_parent(path: &Path, root: &Path) -> Result<PathBuf, PluginFileError> {
        let parent = path.parent().ok_or(PluginFileError::Rejected(
            "File path has no parent directory",
        ))?;
        let canonical_parent = parent
            .canonicalize()
            .map_err(|error| PluginFileError::failed("resolve file parent", error))?;
        if !root.as_os_str().is_empty() && !canonical_parent.starts_with(root) {
            return Err(PluginFileError::OutsideContainment(
                "Plugin path resolves outside its storage directory",
            ));
        }
        let name = path
            .file_name()
            .ok_or(PluginFileError::Rejected("File path has no filename"))?;
        Ok(canonical_parent.join(name))
    }

    fn canonical_root(&self, root: &Path) -> Result<PathBuf, PluginFileError> {
        fs::create_dir_all(root)
            .map_err(|error| PluginFileError::failed("prepare plugin storage", error))?;
        root.canonicalize()
            .map_err(|error| PluginFileError::failed("resolve plugin storage", error))
    }

    pub(super) fn is_private_path(&self, path: &Path) -> Result<bool, PluginFileError> {
        Ok(path.starts_with(self.canonical_root(&self.data_root)?)
            || path.starts_with(self.canonical_root(&self.temp_root)?))
    }
}

fn track_alias(value: &str) -> Option<(&'static str, i64)> {
    let (alias, id) = value.rsplit_once('/')?;
    let alias = match alias {
        "@video" => "@video",
        "@audio" => "@audio",
        "@sub" => "@sub",
        _ => return None,
    };
    Some((alias, id.parse().ok()?))
}

fn normalize_private_relative(relative: &Path) -> Result<PathBuf, PluginFileError> {
    let mut normalized = PathBuf::new();
    for component in relative.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(part) => normalized.push(part),
            Component::ParentDir if normalized.pop() => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(PluginFileError::OutsideContainment(
                    "Plugin path cannot traverse outside its storage directory",
                ));
            }
        }
    }
    Ok(normalized)
}

pub(crate) fn safe_identifier(identifier: &str) -> String {
    let stem = identifier.split('.').next().unwrap_or_default();
    let reserved = matches!(stem, "con" | "prn" | "aux" | "nul")
        || matches!(
            stem.strip_prefix("com")
                .or_else(|| stem.strip_prefix("lpt")),
            Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
        );
    if !identifier.is_empty()
        && identifier.len() <= 128
        && !identifier.ends_with('.')
        && !reserved
        && identifier.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'_')
        })
    {
        return identifier.to_owned();
    }
    // Truncation/replacement merges distinct plugins' private storage. Hash the
    // full identity when it cannot keep a portable filename. The prefix cannot
    // occur in a preserved identifier; uppercase names also need hashing on
    // case-insensitive filesystems. Keep ordinary existing storage paths stable.
    use sha2::{Digest, Sha256};
    format!(
        "~{}",
        crate::hashing::hex(&Sha256::digest(identifier.as_bytes()))
    )
}

#[cfg(test)]
mod tests;
