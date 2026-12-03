//! Read or transform the focused editor's current selection.

use super::{Editor, composition::commit_text, focused_text};
use slint::{
    SharedString,
    private_unstable_api::re_exports::{ItemRef, TextInput, WindowAdapter},
};
use std::{ops::Range, rc::Rc};
use unicode_segmentation::UnicodeSegmentation;

struct Selection {
    adapter: Rc<dyn WindowAdapter>,
    text: SharedString,
    range: Range<usize>,
    cursor: usize,
    read_only: bool,
}

impl Editor {
    fn selection(&self) -> Option<Selection> {
        let adapter = self.0.upgrade()?;
        let item = focused_text(&adapter)?;
        let input = ItemRef::downcast_pin::<TextInput>(item.borrow())?;
        if input.is_password() {
            return None;
        }
        let text = TextInput::FIELD_OFFSETS.text().apply_pin(input).get();
        let (start, end) = input.selection_anchor_and_cursor();
        Some(Selection {
            adapter,
            cursor: input.cursor_position(&text),
            read_only: TextInput::FIELD_OFFSETS.read_only().apply_pin(input).get(),
            text,
            range: start..end,
        })
    }

    pub(in crate::platform) fn text_for_speech(&self) -> Option<String> {
        let selection = self.selection()?;
        let text = if selection.range.is_empty() {
            selection.text.as_str()
        } else {
            &selection.text[selection.range]
        };
        (!text.trim().is_empty()).then(|| text.to_owned())
    }

    pub(in crate::platform) fn transform_text(
        &self,
        apply: bool,
        transform: impl FnOnce(&str) -> String,
    ) -> bool {
        let Some(selection) = self.selection() else {
            return false;
        };
        if selection.read_only {
            return false;
        }
        let Some(range) = edit_range(&selection.text, selection.range) else {
            return false;
        };
        if !apply {
            return true;
        }
        let Ok(cursor) = i32::try_from(selection.cursor) else {
            return false;
        };
        let (Ok(start), Ok(end)) = (i32::try_from(range.start), i32::try_from(range.end)) else {
            return false;
        };
        let original = &selection.text[range];
        let updated = transform(original);
        updated == original
            || commit_text(
                selection.adapter.window(),
                updated,
                Some(start - cursor..end - cursor),
            )
    }
}

fn edit_range(text: &str, selection: Range<usize>) -> Option<Range<usize>> {
    if !selection.is_empty() {
        return Some(selection);
    }
    let cursor = selection.start;
    text.unicode_word_indices()
        .map(|(start, word)| start..start + word.len())
        .find(|word| word.start <= cursor && cursor <= word.end)
}
