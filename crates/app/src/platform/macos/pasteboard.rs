//! Transfer ordered media references through AppKit pasteboards.
use crate::platform::desktop_drop::{parse_reference, parse_references};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_app_kit::{
    NSPasteboard, NSPasteboardType, NSPasteboardTypeFileURL, NSPasteboardTypeString,
    NSPasteboardTypeURL, NSURLNSPasteboardSupport,
};
use objc2_foundation::{NSArray, NSString, NSURL};
use riina_core::playlist::{clipboard_reference, clipboard_references};
use std::ffi::OsString;

#[allow(deprecated)]
pub(in crate::platform) fn types() -> [&'static NSPasteboardType; 5] {
    // SAFETY: AppKit exports these immutable pasteboard type constants.
    unsafe {
        [
            NSPasteboardTypeFileURL,
            objc2_app_kit::NSFilenamesPboardType,
            NSPasteboardTypeURL,
            objc2_app_kit::NSURLPboardType,
            NSPasteboardTypeString,
        ]
    }
}

pub(in crate::platform) fn write_playlist(
    pasteboard: &NSPasteboard,
    paths: &[String],
) -> Result<(), String> {
    let [_, filename_type, _, _, string_type] = types();
    let urls = reference_urls(paths)?;
    let url_objects = urls
        .iter()
        .map(|url| ProtocolObject::from_ref(&**url))
        .collect::<Vec<_>>();
    let url_objects = NSArray::from_slice(&url_objects);
    pasteboard.clearContents();
    if !pasteboard.writeObjects(&url_objects) {
        return Err("Could not write media URLs to the pasteboard".into());
    }
    let legacy_types = NSArray::from_slice(&[filename_type, string_type]);
    // SAFETY: Both entries are exported AppKit pasteboard types. This adds
    // compatibility types to the file-URL items just written; no owner is needed.
    // The return value is the pasteboard change count, with zero on error.
    if unsafe { pasteboard.addTypes_owner(&legacy_types, None) } == 0 {
        return Err("Could not add compatible playlist formats to the pasteboard".into());
    }
    let strings = paths
        .iter()
        .map(|path| NSString::from_str(path))
        .collect::<Vec<_>>();
    let string_refs = strings.iter().map(|path| &**path).collect::<Vec<_>>();
    let filenames = NSArray::from_slice(&string_refs);
    let filenames = filenames.into_super().into_super();
    // SAFETY: NSFilenamesPboardType requires a property-list array of path
    // strings, which `filenames` contains and retains for this call.
    let filenames_written =
        unsafe { pasteboard.setPropertyList_forType(&filenames, filename_type) };
    let text = NSString::from_str(&paths.join("\n"));
    if !filenames_written || !pasteboard.setString_forType(&text, string_type) {
        return Err("Could not write playlist references to the pasteboard".into());
    }
    Ok(())
}

pub(super) fn reference_urls(paths: &[String]) -> Result<Vec<objc2::rc::Retained<NSURL>>, String> {
    paths
        .iter()
        .map(|path| {
            let has_scheme = path.split_once(':').is_some_and(|(scheme, _)| {
                !scheme.is_empty()
                    && scheme.chars().enumerate().all(|(index, character)| {
                        character.is_ascii_alphabetic()
                            || (index > 0
                                && (character.is_ascii_digit()
                                    || matches!(character, '+' | '.' | '-')))
                    })
            });
            if has_scheme {
                NSURL::URLWithString(&NSString::from_str(path))
            } else {
                Some(NSURL::fileURLWithPath(&NSString::from_str(path)))
            }
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| "A playlist reference could not be represented as a URL".to_owned())
}

pub(in crate::platform) fn has_references(board: &NSPasteboard) -> bool {
    board
        .availableTypeFromArray(&NSArray::from_slice(&types()))
        .is_some()
}

pub(in crate::platform) fn read_playlist(board: &NSPasteboard) -> Vec<String> {
    let paths = read_native_references(board, clipboard_reference);
    if !paths.is_empty() {
        return paths;
    }
    let [.., text] = types();
    board
        .stringForType(text)
        .map_or_else(Vec::new, |text| clipboard_references(&text.to_string()))
}

pub(in crate::platform) fn read_drop(board: &NSPasteboard) -> Vec<OsString> {
    let paths = read_native_references(board, |name| parse_reference(name, true));
    if !paths.is_empty() {
        return paths.into_iter().map(OsString::from).collect();
    }
    let [.., text] = types();
    board
        .stringForType(text)
        .map_or_else(Vec::new, |text| parse_references(&text.to_string(), true))
}

fn read_native_references(
    board: &NSPasteboard,
    parse_filename: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    let [file_url, filenames, url, legacy_url, _] = types();
    let items = item_references(board, file_url, url);
    // IINA can write the whole selection in this array. Other senders publish
    // only the local files there and include streams in the separate URL items.
    if let Some(names) = board
        .propertyListForType(filenames)
        .and_then(|list| list.downcast::<NSArray<AnyObject>>().ok())
    {
        let paths: Vec<_> = names
            .iter()
            .filter_map(|name| name.downcast_ref::<NSString>().map(ToString::to_string))
            .filter_map(|name| parse_filename(&name))
            .collect();
        if paths.len() > items.len() {
            return paths;
        }
    }
    if !items.is_empty() {
        return items;
    }
    if board
        .availableTypeFromArray(&NSArray::from_slice(&[legacy_url]))
        .is_some()
        && let Some(url) = NSURL::URLFromPasteboard(board).and_then(|url| url.absoluteString())
        && let Some(reference) = parse_reference(&url.to_string(), false)
    {
        return vec![reference];
    }
    Vec::new()
}

fn item_references(
    board: &NSPasteboard,
    file_url: &NSPasteboardType,
    url: &NSPasteboardType,
) -> Vec<String> {
    board.pasteboardItems().map_or_else(Vec::new, |items| {
        items
            .iter()
            .filter_map(|item| {
                // macOS 26 derives a file-URL entry from each name in the
                // legacy filename array, a stream address included, so an
                // item's own URL comes first.
                [url, file_url]
                    .into_iter()
                    .filter_map(|kind| item.stringForType(kind))
                    .find_map(|value| parse_reference(&value.to_string(), false))
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_app_kit::NSPasteboardItem;

    #[test]
    fn mixed_pasteboard_items_and_legacy_file_arrays_keep_their_order() {
        let board = NSPasteboard::pasteboardWithUniqueName();
        // A fresh board's change count is zero, which `addTypes` would
        // return below even on success.
        board.clearContents();
        let [file_url, filenames, url, ..] = types();
        let link = "https://example.test/片 one.mkv?sig=A%2fb+Z";
        let encoded = "https://example.test/%E7%89%87%20one.mkv?sig=A%2fb+Z";
        let stream = NSPasteboardItem::new();
        assert!(stream.setString_forType(&NSString::from_str(link), url));
        let file = NSPasteboardItem::new();
        assert!(file.setString_forType(&NSString::from_str("file:///tmp/a%0Ab.mkv"), file_url));
        let objects = [
            ProtocolObject::from_ref(&*stream),
            ProtocolObject::from_ref(&*file),
        ];
        assert!(board.writeObjects(&NSArray::from_slice(&objects)));
        assert_eq!(read_drop(&board), [encoded, "/tmp/a\nb.mkv"]);
        assert_eq!(read_playlist(&board), [encoded, "/tmp/a\nb.mkv"]);

        // A sender can advertise its local files alone for legacy consumers.
        // SAFETY: the private board receives an AppKit type with no deferred owner.
        let change = unsafe { board.addTypes_owner(&NSArray::from_slice(&[filenames]), None) };
        assert_ne!(change, 0);
        let local = NSArray::from_retained_slice(&[NSString::from_str("/tmp/a\nb.mkv")]);
        // SAFETY: this type expects a retained array of filename strings.
        assert!(unsafe {
            board.setPropertyList_forType(&local.into_super().into_super(), filenames)
        });
        assert_eq!(read_playlist(&board), [encoded, "/tmp/a\nb.mkv"]);
        assert_eq!(read_drop(&board), [encoded, "/tmp/a\nb.mkv"]);

        board.clearContents();
        // AppKit interprets this format as filenames and can re-encode URLs.
        let names = ["/tmp/a\nb.mkv", "/tmp/山 clip.mkv"];
        let paths = NSArray::from_retained_slice(&names.map(NSString::from_str));
        // SAFETY: the private board declares a valid format with no deferred owner.
        let declared =
            unsafe { board.declareTypes_owner(&NSArray::from_slice(&[filenames]), None) };
        assert_ne!(declared, 0);
        // SAFETY: the private board receives a retained property-list array of strings.
        assert!(unsafe {
            board.setPropertyList_forType(&paths.into_super().into_super(), filenames)
        });
        assert_eq!(read_drop(&board), names);
        assert_eq!(read_playlist(&board), names);
        board.clearContents();
    }

    #[test]
    fn copying_a_mixed_playlist_keeps_literal_filenames_and_repeated_entries() {
        let board = NSPasteboard::pasteboardWithUniqueName();
        let stream = "https://example.test/clip.mkv?sig=A%2fb+Z";
        let paths = ["/tmp/a\nb #.mkv", stream, "/tmp/a\nb #.mkv"].map(str::to_owned);
        write_playlist(&board, &paths).unwrap();
        assert!(has_references(&board));
        assert_eq!(read_playlist(&board), paths);
        board.clearContents();
    }

    #[test]
    fn an_older_app_can_put_a_single_url_on_the_pasteboard() {
        let board = NSPasteboard::pasteboardWithUniqueName();
        let [_, _, _, legacy_url, _] = types();
        let stream = "https://example.test/clip.mkv";
        // SAFETY: this board only declares a retained AppKit type with no deferred owner.
        let change = unsafe { board.declareTypes_owner(&NSArray::from_slice(&[legacy_url]), None) };
        assert_ne!(change, 0);
        NSURL::URLWithString(&NSString::from_str(stream))
            .unwrap()
            .writeToPasteboard(&board);
        assert!(has_references(&board));
        assert_eq!(read_playlist(&board), [stream]);
        board.clearContents();
    }
}
