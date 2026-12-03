//! Apply menu-based text transformations to the focused editor.

use super::{Editor, composition::commit_text, focused_text};
use slint::private_unstable_api::re_exports::{ItemRef, TextInput};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

impl Editor {
    pub(in crate::platform) fn transform_text(
        &self,
        apply: bool,
        transform: impl FnOnce(&str) -> String,
    ) -> bool {
        let Some(adapter) = self.0.upgrade() else {
            return false;
        };
        let Some(item) = focused_text(&adapter) else {
            return false;
        };
        let Some(input) = ItemRef::downcast_pin::<TextInput>(item.borrow()) else {
            return false;
        };
        if input.is_password() || TextInput::FIELD_OFFSETS.read_only().apply_pin(input).get() {
            return false;
        }
        let text = TextInput::FIELD_OFFSETS.text().apply_pin(input).get();
        let (start, end) = input.selection_anchor_and_cursor();
        let Some(range) = edit_range(&text, start, end) else {
            return false;
        };
        if !apply {
            return true;
        }
        let Ok(cursor) = i32::try_from(input.cursor_position(&text)) else {
            return false;
        };
        let (Ok(start), Ok(end)) = (i32::try_from(range.start), i32::try_from(range.end)) else {
            return false;
        };
        let original = &text[range];
        let updated = transform(original);
        updated == original
            || commit_text(
                adapter.window(),
                updated,
                Some(start - cursor..end - cursor),
            )
    }
}

fn edit_range(text: &str, start: usize, end: usize) -> Option<Range<usize>> {
    if start < end {
        return Some(start..end);
    }
    text.unicode_word_indices()
        .map(|(start, word)| start..start + word.len())
        .find(|word| word.start <= start && start <= word.end)
}
