//! Resolve selected references before shared media discovery.
mod internet_shortcut;

use crate::media_open::MediaOpenError;
use riina_core::media_reference::{file_url_path, is_file_url_candidate};
use std::path::Path;

pub(crate) fn prepare_cancellable(
    paths: Vec<String>,
    open_media: bool,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<String>, MediaOpenError> {
    let paths = resolve_selection(paths, &cancelled)?;
    prepare_resolved(paths, open_media, cancelled)
}

pub(crate) fn prepare_plugin_sources(
    paths: Vec<String>,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<String>, MediaOpenError> {
    // The plugin's reviewed file remains the playback reference.
    let paths = resolve_selection_with(paths, &cancelled, |path| Ok(resolve_alias(path)))?;
    prepare_resolved(paths, true, cancelled)
}

pub(crate) fn resolve_selection(
    paths: Vec<String>,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<String>, MediaOpenError> {
    resolve_selection_with(paths, cancelled, resolve_reference)
}

fn resolve_selection_with(
    paths: Vec<String>,
    cancelled: impl Fn() -> bool,
    resolve: impl Fn(String) -> Result<String, MediaOpenError>,
) -> Result<Vec<String>, MediaOpenError> {
    let mut resolved = Vec::with_capacity(paths.len());
    let mut first_error = None;
    for path in paths {
        if cancelled() {
            return Err(MediaOpenError::Cancelled);
        }
        match resolve(path) {
            Ok(path) => resolved.push(path),
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    if cancelled() {
        return Err(MediaOpenError::Cancelled);
    }
    // Keep an actionable error when none of the selected references resolve.
    if resolved.is_empty()
        && let Some(error) = first_error
    {
        return Err(error);
    }
    Ok(resolved)
}

pub(crate) fn resolve_reference(path: String) -> Result<String, MediaOpenError> {
    if riina_core::media_reference::is_network_url_candidate(&path) {
        return riina_core::stream_address::stream_address(&path)
            .map(|address| address.url.into_owned())
            .map_err(MediaOpenError::StreamAddress);
    }
    internet_shortcut::resolve(resolve_alias(decode_local_url(path)?))
}

pub(crate) fn local_url_path(reference: &str) -> Option<String> {
    let path = file_url_path(reference)?;
    #[cfg(windows)]
    let path = path.replace('/', "\\");
    Path::new(&path).is_absolute().then_some(path)
}

fn decode_local_url(path: String) -> Result<String, MediaOpenError> {
    if is_file_url_candidate(&path) {
        local_url_path(&path).ok_or(MediaOpenError::Rejected("Enter a valid absolute file URL"))
    } else {
        Ok(path)
    }
}

pub(crate) fn is_shortcut_reference(path: &str) -> bool {
    is_local_reference(path)
        && (internet_shortcut::is_path(path)
            || (cfg!(windows)
                && std::path::Path::new(path)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("lnk"))))
}

fn resolve_alias(path: String) -> String {
    if is_local_reference(&path) {
        crate::platform::resolve_alias_path(&path)
    } else {
        path
    }
}

fn is_local_reference(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\0')
        && !riina_core::media_reference::is_network_url_candidate(path)
}

pub(crate) fn prepare_resolved(
    paths: Vec<String>,
    open_media: bool,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<String>, MediaOpenError> {
    riina_core::file_selection::prepare_cancellable(
        paths,
        open_media,
        crate::platform::natural_compare,
        cancelled,
    )
    .map_err(MediaOpenError::Discovery)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn a_local_url_uses_the_same_folder_scan_and_identity_as_a_native_path()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = riina_test_support::TempDir::new("open-local-url")?;
        let folder = temp.path().join("Cours #2%20");
        std::fs::create_dir(&folder)?;
        let early = folder.join("Clip 2.mkv");
        let late = folder.join("Clip 10.mkv");
        std::fs::write(&early, [])?;
        std::fs::write(&late, [])?;
        let uri = |path: &Path| {
            url::Url::from_file_path(path)
                .map(|url| url.to_string().replacen("file://", "file://localhost", 1))
                .map_err(|()| "Could not make the fixture's local file URL")
        };
        let native = |path: &Path| path.to_string_lossy().into_owned();
        let invalid = "file:///x%00.mkv";
        let mixed = [uri(&folder)?, invalid.into(), native(&late)].into();
        assert_eq!(
            super::prepare_cancellable(mixed, true, || false)?,
            [native(&early), native(&late)]
        );
        assert_eq!(
            super::prepare_cancellable(vec![uri(&early)?], true, || false)?,
            [native(&early)]
        );
        for invalid in ["file://", "file:relative.mkv", "file:///x%00.mkv"] {
            assert!(
                super::resolve_reference(invalid.into()).is_err(),
                "{invalid}"
            );
        }
        assert_eq!(
            super::prepare_cancellable(vec![invalid.into(), "https://[".into()], true, || false)
                .map_err(|error| error.to_string()),
            Err("Enter a valid absolute file URL".into())
        );
        Ok(())
    }

    #[test]
    fn native_filename_order_is_used_for_shared_selection() {
        assert_eq!(
            super::prepare_cancellable(
                vec!["media/clip10.mkv".into(), "media/clip2.mkv".into()],
                true,
                || false,
            )
            .unwrap(),
            ["media/clip2.mkv", "media/clip10.mkv"]
        );
    }

    #[test]
    fn only_user_selections_resolve_internet_shortcuts_before_discovery() {
        let directory = riina_test_support::TempDir::new("internet-shortcut-selection").unwrap();
        let shortcut = directory.path().join("Séance.URL");
        let contents =
            "[InternetShortcut]\r\nURL=https://example.test/片 {50%}.mkv?sig=A%2fb+Z\r\n";
        std::fs::write(
            &shortcut,
            std::iter::once(0xfeff)
                .chain(contents.encode_utf16())
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        )
        .unwrap();
        let path = shortcut.into_os_string().into_string().unwrap();
        let selected = || vec![path.clone()];
        for open in [true, false] {
            assert_eq!(
                super::prepare_cancellable(selected(), open, || false).unwrap(),
                ["https://example.test/%E7%89%87%20%7B50%25%7D.mkv?sig=A%2fb+Z"]
            );
        }
        assert_eq!(
            super::prepare_plugin_sources(selected(), || false).unwrap(),
            std::slice::from_ref(&path)
        );
        assert!(super::prepare_cancellable(selected(), true, || true).is_err());
    }
}
