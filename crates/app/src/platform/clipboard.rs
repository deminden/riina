//! Keep the clipboard provider alive, including desktops with selection ownership.
use std::{borrow::Cow, cell::RefCell};

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(super) mod uri_list;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

thread_local! {
    static CLIPBOARD: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) };
}
pub(crate) fn copy_pixels(pixels: &riina_core::CapturedFrame) -> Result<(), String> {
    CLIPBOARD.with(|provider| {
        let mut provider = provider.borrow_mut();
        if provider.is_none() {
            *provider = Some(arboard::Clipboard::new().map_err(|error| error.to_string())?);
        }
        provider
            .as_mut()
            .ok_or("Clipboard is unavailable")?
            .set_image(arboard::ImageData {
                width: pixels.width as usize,
                height: pixels.height as usize,
                bytes: Cow::Borrowed(&pixels.rgba),
            })
            .map_err(|error| error.to_string())
    })
}

pub(crate) fn copy_text(text: &str) -> Result<(), String> {
    CLIPBOARD.with(|provider| {
        let mut provider = provider.borrow_mut();
        if provider.is_none() {
            *provider = Some(arboard::Clipboard::new().map_err(|error| error.to_string())?);
        }
        provider
            .as_mut()
            .ok_or("Clipboard is unavailable")?
            .set_text(text.to_owned())
            .map_err(|error| error.to_string())
    })
}

pub(crate) fn copy_playlist_references(
    _window: &slint::Window,
    paths: &[String],
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSPasteboard;

        super::macos::pasteboard::write_playlist(&NSPasteboard::generalPasteboard(), paths)
    }
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        let text = paths.join("\n");
        #[cfg(target_os = "windows")]
        if !paths.is_empty()
            && paths
                .iter()
                .all(|path| std::path::Path::new(path).is_absolute() && !path.contains('\0'))
        {
            return windows::copy_file_list(_window, paths, &text);
        }
        #[cfg(target_os = "linux")]
        if !paths.is_empty()
            && let Some(uris) = uri_list::encode(paths)
            && (wayland::copy_references(&uris, &text).is_ok()
                || x11::copy_references(uris, &text).is_ok())
        {
            return Ok(());
        }
        copy_text(&text)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        copy_text(&paths.join("\n"))
    }
}

pub(crate) struct PlaylistPaste {
    paths: Vec<String>,
    #[cfg(target_os = "linux")]
    arboard_file_list: bool,
}

impl PlaylistPaste {
    fn new(paths: Vec<String>) -> Self {
        Self {
            paths,
            #[cfg(target_os = "linux")]
            arboard_file_list: false,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    pub(crate) fn into_paths(self) -> Vec<String> {
        #[cfg(target_os = "linux")]
        if self.arboard_file_list {
            return repair_arboard_file_list(self.paths);
        }
        self.paths
    }
}

pub(crate) fn read_playlist_references() -> Result<PlaylistPaste, String> {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSPasteboard;

        let paths = super::macos::pasteboard::read_playlist(&NSPasteboard::generalPasteboard());
        if paths.is_empty() {
            return Err("Clipboard contains no playlist references".into());
        }
        Ok(PlaylistPaste::new(paths))
    }
    #[cfg(not(target_os = "macos"))]
    {
        #[cfg(target_os = "linux")]
        if let Some(paths) = wayland::read_references() {
            return paths.map(PlaylistPaste::new);
        }
        #[cfg(target_os = "linux")]
        if let Some(paths) = x11::read_owned_references() {
            return Ok(PlaylistPaste::new(paths));
        }

        let mut clipboard = arboard::Clipboard::new().map_err(|error| error.to_string())?;
        if let Ok(files) = clipboard.get().file_list()
            && !files.is_empty()
        {
            let paths = files
                .into_iter()
                .map(|path| {
                    path.into_os_string()
                        .into_string()
                        .map_err(|_| "A clipboard path contains invalid Unicode".to_owned())
                })
                .collect::<Result<_, _>>()?;
            return Ok(PlaylistPaste {
                paths,
                #[cfg(target_os = "linux")]
                arboard_file_list: true,
            });
        }
        clipboard
            .get_text()
            .map(|text| PlaylistPaste::new(riina_core::playlist::clipboard_references(&text)))
            .map_err(|error| error.to_string())
    }
}

pub(crate) fn playlist_paste_available() -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSPasteboard;

        super::macos::pasteboard::has_references(&NSPasteboard::generalPasteboard())
    }
    #[cfg(target_os = "windows")]
    {
        use clipboard_win::{formats, is_format_avail};

        is_format_avail(formats::CF_HDROP) || is_format_avail(formats::CF_UNICODETEXT)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        #[cfg(target_os = "linux")]
        if let Some(available) = wayland::references_available() {
            return available;
        }

        read_playlist_references().is_ok_and(|paths| !paths.is_empty())
    }
}

#[cfg(target_os = "linux")]
fn repair_arboard_file_list(paths: Vec<String>) -> Vec<String> {
    use std::path::Path;
    paths
        .into_iter()
        .map(|path| {
            // arboard 3.6.1 includes the CR of a CRLF separator in file-list paths.
            let repaired = path
                .strip_suffix('\r')
                .filter(|candidate| !Path::new(&path).exists() && Path::new(candidate).exists());
            repaired.map(str::to_owned).unwrap_or(path)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    #[test]
    fn uri_list_repair_preserves_a_real_carriage_return_in_a_linux_filename() {
        let folder = riina_test_support::TempDir::new("clipboard-uri-list").unwrap();
        let ordinary = folder.path().join("ordinary");
        let literal = folder.path().join("literal\r");
        std::fs::write(&ordinary, []).unwrap();
        std::fs::write(&literal, []).unwrap();
        let ordinary = ordinary.to_str().unwrap();
        let literal = literal.to_str().unwrap();
        let paths = vec![
            format!("{ordinary}\r"),
            format!("{literal}\r"),
            literal.into(),
        ];
        assert_eq!(
            super::repair_arboard_file_list(paths),
            [ordinary, literal, literal]
        );
    }

    #[test]
    #[ignore = "writes the original preview fixture to the native clipboard; run explicitly"]
    fn native_clipboard_fixture_round_trip() {
        let path = riina_test_support::fixture("preview-rgb16.png").unwrap();
        let image = slint::Image::load_from_path(&path).unwrap();
        let expected = image.to_rgba8().unwrap();
        let frame = riina_core::CapturedFrame::new(
            expected.width(),
            expected.height(),
            expected.width() as usize * 4,
            expected.as_bytes(),
        )
        .unwrap();
        super::copy_pixels(&frame).unwrap();
        let actual = arboard::Clipboard::new().unwrap().get_image().unwrap();
        assert_eq!((actual.width, actual.height), (96, 64));
        assert!(
            actual.bytes.as_ref() == expected.as_bytes(),
            "Clipboard pixels differ from fixture"
        );
    }
    #[test]
    #[ignore = "requires clipboard containing a test capture and RIINA_SCREENSHOT_REFERENCE saved frame"]
    fn native_clipboard_pixels_match_saved_reference() {
        let path =
            std::env::var_os("RIINA_SCREENSHOT_REFERENCE").expect("Saved test frame required");
        let expected = slint::Image::load_from_path(std::path::Path::new(&path))
            .unwrap()
            .to_rgba8()
            .unwrap();
        let actual = arboard::Clipboard::new().unwrap().get_image().unwrap();
        assert_eq!(
            (actual.width, actual.height),
            (expected.width() as usize, expected.height() as usize)
        );
        assert!(
            actual.bytes.as_ref() == expected.as_bytes(),
            "Clipboard pixels differ from saved reference"
        );
    }
}
