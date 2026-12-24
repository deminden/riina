//! Publish complete cached subtitle files with stable names for export.
use crate::subtitles::SubtitleProviderError;
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) fn download_cache_root() -> Option<PathBuf> {
    Some(crate::platform::cache_directory()?.join("online-subtitles"))
}

pub(super) fn save_download(name: &str, bytes: &[u8]) -> Result<PathBuf, SubtitleProviderError> {
    cache_download(name, bytes, None)
}

pub(super) fn save_vobsub(
    name: &str,
    index: &[u8],
    packets: &[u8],
) -> Result<PathBuf, SubtitleProviderError> {
    cache_download(name, index, Some(packets))
}

fn cache_download(
    name: &str,
    bytes: &[u8],
    packets: Option<&[u8]>,
) -> Result<PathBuf, SubtitleProviderError> {
    let root = download_cache_root().ok_or("The user cache directory is unavailable")?;
    std::fs::create_dir_all(&root).map_err(SubtitleProviderError::failed(
        "Could not prepare subtitle cache",
    ))?;
    save_at(&root, &safe_file_name(name), bytes, packets).map_err(SubtitleProviderError::failed(
        "Could not save downloaded subtitle",
    ))
}

fn save_at(root: &Path, name: &str, bytes: &[u8], packets: Option<&[u8]>) -> io::Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    for _ in 0..16 {
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = root.join(format!("{stamp}-{sequence}-{name}"));
        // The decoder can open the index as soon as the pair has been saved.
        let sidecar = match packets
            .map(|data| PendingSubtitle::create(&path.with_extension("sub"), data))
            .transpose()
        {
            Ok(sidecar) => sidecar,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        match PendingSubtitle::create(&path, bytes) {
            Ok(file) => file.keep(),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
        if let Some(sidecar) = sidecar {
            sidecar.keep();
        }
        return Ok(path);
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Could not allocate a unique subtitle cache file",
    ))
}

/// Own an exclusively created file until the rest of the subtitle is ready.
pub(crate) struct PendingSubtitle {
    path: Option<PathBuf>,
}

impl PendingSubtitle {
    pub(crate) fn create(path: &Path, bytes: &[u8]) -> io::Result<Self> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        let pending = Self {
            path: Some(path.to_owned()),
        };
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        written?;
        Ok(pending)
    }

    pub(crate) fn keep(mut self) {
        self.path.take();
    }
}

impl Drop for PendingSubtitle {
    fn drop(&mut self) {
        if let Some(path) = self.path.take()
            && let Err(error) = std::fs::remove_file(path)
        {
            crate::diagnostics::warn!("Could not remove an incomplete subtitle: {error}");
        }
    }
}

pub(super) fn safe_file_name(name: &str) -> String {
    let leaf = name.rsplit(['/', '\\']).next().unwrap_or("subtitle.srt");
    let clean = leaf
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(character, '<' | '>' | ':' | '"' | '|' | '?' | '*')
            {
                '_'
            } else {
                character
            }
        })
        .collect::<String>();
    // File systems allow 255 bytes or characters, and the cache adds a unique prefix.
    const MAX_STEM_BYTES: usize = 180;
    match clean.rsplit_once('.') {
        Some((stem, extension))
            if !stem.is_empty()
                && matches!(
                    extension.to_ascii_lowercase().as_str(),
                    "srt" | "ass" | "ssa" | "vtt" | "sub" | "sup" | "idx"
                ) =>
        {
            let stem = &stem[..stem.floor_char_boundary(MAX_STEM_BYTES)];
            format!("{stem}.{extension}")
        }
        _ => "subtitle.srt".into(),
    }
}

#[cfg(test)]
mod tests;
