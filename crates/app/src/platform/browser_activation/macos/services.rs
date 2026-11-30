//! Interpret the plain-text selection delivered by AppKit's Services menu.

use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};

pub(super) fn selected_media(board: Option<&NSPasteboard>) -> Result<String, &'static str> {
    // SAFETY: AppKit exports this immutable pasteboard type constant.
    let text_type = unsafe { NSPasteboardTypeString };
    let text = board
        .and_then(|board| board.stringForType(text_type))
        .ok_or("Select a media URL to open in Riina")?;
    parse_selection(&text.to_string()).ok_or("Select one valid media URL to open in Riina")
}

fn parse_selection(text: &str) -> Option<String> {
    let text = text.trim_matches(['\r', '\n', '\t']);
    if text.len() > 16 * 1024 || text.chars().any(char::is_control) {
        return None;
    }
    crate::platform::desktop_drop::parse_reference(text, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::{NSArray, NSString};

    #[test]
    fn services_read_one_selected_media_reference_from_the_pasteboard() {
        let board = NSPasteboard::pasteboardWithUniqueName();
        assert!(selected_media(Some(&board)).is_err());
        // SAFETY: the unique pasteboard has no owner and AppKit exports the
        // immutable type constant used to declare its text payload.
        let text_type = unsafe {
            let text_type = NSPasteboardTypeString;
            board.declareTypes_owner(&NSArray::from_slice(&[text_type]), None);
            text_type
        };
        let stream = " https://münchen.example/片 one.mkv?sig=A%2fb+Z\n";
        assert!(board.setString_forType(&NSString::from_str(stream), text_type));
        assert_eq!(
            selected_media(Some(&board)).unwrap(),
            "https://xn--mnchen-3ya.example/%E7%89%87%20one.mkv?sig=A%2fb+Z"
        );
        assert_eq!(parse_selection("/tmp/Film ").as_deref(), Some("/tmp/Film "));
        assert_eq!(
            parse_selection("file:///tmp/Film%20one.mkv").as_deref(),
            Some("/tmp/Film one.mkv")
        );
        for text in [
            "arbitrary selected text",
            "riina://open?url=https://example.test/media",
            "https://example.test/one\nhttps://example.test/two",
            "file:///tmp/Film%00.mkv",
        ] {
            assert!(parse_selection(text).is_none(), "{text}");
        }
        assert!(parse_selection(&"x".repeat(16 * 1024 + 1)).is_none());
    }
}
