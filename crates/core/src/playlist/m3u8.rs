//! Write playlist entries independently of the destination directory.

use crate::{
    PlaylistEntry,
    media_reference::{absolute_playback_reference, mpv_url_scheme},
};
use std::{borrow::Cow, io, path::Path};

/// Encode the observed playlist in order, including repeated entries and URL spelling.
///
/// # Errors
/// Returns an error if the playlist is empty or an entry cannot be represented.
pub fn format_m3u8(entries: &[PlaylistEntry]) -> io::Result<String> {
    if entries.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "There is no playlist to save",
        ));
    }
    let mut playlist = String::new();
    for entry in entries {
        playlist.push_str(&reference(&entry.filename)?);
        playlist.push('\n');
    }
    Ok(playlist)
}

fn reference(filename: &str) -> io::Result<Cow<'_, str>> {
    let invalid_entry = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "The playlist contains a path that cannot be saved as M3U8",
        )
    };
    if filename.is_empty() || filename.contains(['\r', '\n', '\0']) {
        return Err(invalid_entry());
    }
    if mpv_url_scheme(filename).is_some() || filename == "-" {
        return if filename.trim_ascii() == filename
            && !filename.bytes().any(|b| b.is_ascii_control())
        {
            Ok(Cow::Borrowed(filename))
        } else {
            Err(invalid_entry())
        };
    }

    // A relative entry in the output would be interpreted from the new playlist's folder.
    let path = absolute_playback_reference(filename)?;
    if path.trim_ascii_end() == path.as_ref() && !path.bytes().any(|b| b.is_ascii_control()) {
        return Ok(path);
    }
    // Headerless playlists are probed as text, and the line reader strips
    // surrounding whitespace. Encode significant whitespace in a file URL.
    #[cfg(windows)]
    if path.starts_with(r"\\?\") {
        return Err(invalid_entry());
    }
    let url = url::Url::from_file_path(Path::new(path.as_ref())).map_err(|()| invalid_entry())?;
    #[cfg(windows)]
    if let Some(host) = url.host_str() {
        // mpv decodes the portion after file:// as a native path.
        return Ok(Cow::Owned(format!("file:////{host}{}", url.path())));
    }
    Ok(Cow::Owned(url.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_are_not_reinterpreted_as_comments_or_trimmed() {
        for name in ["#Café.mkv", "  短編.mkv"] {
            assert_eq!(
                reference(name).unwrap().as_ref(),
                std::path::absolute(name).unwrap().to_str().unwrap()
            );
        }
    }

    #[test]
    fn scheme_references_keep_their_spelling() {
        for reference_value in [
            "https://example.test/stream?sig=A%2fb+Z",
            "edl://%5%a.mkv",
            "-",
        ] {
            assert_eq!(reference(reference_value).unwrap(), reference_value);
        }
        assert!(reference("https://example.test/stream ").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn significant_trailing_space_is_preserved_as_a_file_url() {
        assert_eq!(
            reference("/media/Clip #2.mkv ").unwrap(),
            "file:///media/Clip%20%232.mkv%20"
        );
    }

    #[cfg(windows)]
    #[test]
    fn encoded_network_share_stays_absolute_for_mpv() {
        assert_eq!(
            reference(r"\\server\share\Clip #2.mkv ").unwrap(),
            "file:////server/share/Clip%20%232.mkv%20"
        );
        assert!(reference(r"\\?\C:\media\verbatim space.mkv ").is_err());
    }
}
