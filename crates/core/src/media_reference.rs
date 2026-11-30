//! Validation shared by media dialogs, startup arguments, and playlist loading.
mod file_url;

pub use file_url::file_url_path;

use std::{borrow::Cow, io, path::Path};
use url::Url;

pub fn is_file_url_candidate(reference: &str) -> bool {
    reference
        .split_once(':')
        .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("file"))
}

/// Recognize the URI schemes that mpv distinguishes from ordinary filenames.
pub fn mpv_url_scheme(reference: &str) -> Option<&str> {
    let (scheme, _) = reference.split_once("://")?;
    let (first, rest) = scheme.as_bytes().split_first()?;
    (first.is_ascii_alphabetic()
        && rest
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+.-".contains(byte)))
    .then_some(scheme)
}

/// Anchor a relative playback path in the current working directory.
///
/// Preserve engine protocols, stdin, and absolute path spelling.
///
/// # Errors
/// Returns an error if the relative path cannot be made absolute or encoded in UTF-8.
pub fn absolute_playback_reference(reference: &str) -> io::Result<Cow<'_, str>> {
    if reference == "-" || mpv_url_scheme(reference).is_some() || Path::new(reference).is_absolute()
    {
        return Ok(Cow::Borrowed(reference));
    }
    let path = std::path::absolute(reference)?;
    path.into_os_string()
        .into_string()
        .map(Cow::Owned)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Media path is not UTF-8"))
}

/// Compare mpv's ordinary spelling with paths returned by Windows canonicalization.
pub(crate) fn native_path_spelling(path: &str) -> (bool, &str) {
    #[cfg(target_os = "windows")]
    {
        if let Some(path) = path.strip_prefix(r"\\?\UNC\") {
            return (true, path);
        }
        if let Some(path) = path.strip_prefix(r"\\?\") {
            return (false, path);
        }
        if let Some(path) = path.strip_prefix(r"\\") {
            return (true, path);
        }
    }
    (false, path)
}

/// Compare local paths while allowing the forms returned by Windows canonicalization.
pub fn same_native_path(left: &str, right: &str) -> bool {
    native_path_spelling(left) == native_path_spelling(right)
}

const STREAM_SCHEMES: &[&str] = &[
    "ftp", "ftps", "http", "https", "mms", "mmsh", "mmst", "rtmp", "rtmpe", "rtmps", "rtmpt",
    "rtmpte", "rtmpts", "rtp", "rtsp", "rtsps", "smb", "srt", "srtp", "tcp", "udp", "ytdl",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkUrlError {
    Parse(url::ParseError),
    InvalidCharacters,
    UnsupportedScheme,
    MissingHost,
}

impl std::fmt::Display for NetworkUrlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Enter a valid supported stream URL")
    }
}

impl std::error::Error for NetworkUrlError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Parse(error) => Some(error),
            _ => None,
        }
    }
}

/// Validate a network media URL while preserving its original spelling and
/// escaping for the native playback engine.
pub fn validate_network_url(value: &str) -> Result<&str, NetworkUrlError> {
    let value = value.trim();
    let parsed = Url::parse(value).map_err(NetworkUrlError::Parse)?;
    if value.contains('\0') || value.chars().any(char::is_whitespace) {
        return Err(NetworkUrlError::InvalidCharacters);
    }
    if !STREAM_SCHEMES.contains(&parsed.scheme()) {
        return Err(NetworkUrlError::UnsupportedScheme);
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return Err(NetworkUrlError::MissingHost);
    }
    Ok(value)
}

/// Return whether an argument uses a supported network scheme even when its
/// authority or the rest of the URL is malformed.
pub fn is_network_url_candidate(value: &str) -> bool {
    let Some((scheme, _)) = value.trim().split_once("://") else {
        return false;
    };
    let scheme = scheme.to_ascii_lowercase();
    STREAM_SCHEMES.contains(&scheme.as_str())
}

#[cfg(test)]
mod tests {
    use super::{is_network_url_candidate, validate_network_url};

    #[test]
    fn accepts_common_engine_stream_protocols_without_rewriting_the_url() {
        for value in [
            "https://media.example/video.m3u8?token=a%2Fb",
            "ftp://media.example/archive.mkv",
            "rtmp://media.example/live/channel",
            "srt://media.example:9000?mode=caller",
            "udp://239.1.2.3:1234",
            "smb://nas.example/video/movie.mkv",
            "ytdl://https://video.example/watch?id=42",
        ] {
            assert!(is_network_url_candidate(value), "{value}");
            assert_eq!(validate_network_url(value), Ok(value));
        }
    }

    #[test]
    fn rejects_malformed_stream_urls_and_nonstream_schemes() {
        for (value, candidate) in [
            ("https://", true),
            ("rtsp:// media.example/live", true),
            ("javascript://example.invalid/run", false),
            ("file:///C:/Videos/movie.mkv", false),
        ] {
            assert_eq!(is_network_url_candidate(value), candidate, "{value}");
            assert!(validate_network_url(value).is_err(), "{value}");
        }
    }

    #[test]
    fn a_windows_drive_path_is_not_mistaken_for_a_stream_url() {
        let path = "C:/Videos/movie.mkv";
        assert!(!is_network_url_candidate(path));
        assert!(validate_network_url(path).is_err());
    }
}
