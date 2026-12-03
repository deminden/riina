//! Incremental selection over the complete catalog, including unmounted rows.

use crate::CatalogRow;
use icu_casemap::CaseMapperBorrowed;
use icu_normalizer::ComposingNormalizerBorrowed;
use slint::{Model, ModelRc, SharedString};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(1);
const MAX_PREFIX_BYTES: usize = 128;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum TypeSelectionResult {
    Unhandled,
    Unchanged,
    Selected(usize),
}

#[derive(Clone, Copy)]
pub(super) enum TypeSelectionText<'a> {
    Playlist,
    Track { none: &'a str },
}

impl TypeSelectionText<'_> {
    fn matches(self, row: &CatalogRow, prefix: &str) -> bool {
        match self {
            Self::Playlist => {
                folded(&row.label).starts_with(prefix) || folded(&row.detail).starts_with(prefix)
            }
            Self::Track { none } => {
                let label = if row.token == "no" && row.label == "<None>" {
                    none
                } else {
                    row.label.as_str()
                };
                folded(label).starts_with(prefix)
            }
        }
    }
}

#[derive(Default)]
pub(super) struct TypeSelection {
    prefix: String,
    focus: SharedString,
    last_input: Option<Instant>,
}

impl TypeSelection {
    pub(super) fn reset(&mut self, now: Instant) -> bool {
        let was_active = self
            .last_input
            .take()
            .is_some_and(|last| now - last < TIMEOUT);
        self.prefix.clear();
        self.focus = SharedString::default();
        was_active
    }

    pub(super) fn find(
        &mut self,
        rows: &ModelRc<CatalogRow>,
        current: usize,
        text: &str,
        now: Instant,
        titles: TypeSelectionText<'_>,
    ) -> TypeSelectionResult {
        let Some(row) = rows.row_data(current) else {
            return TypeSelectionResult::Unhandled;
        };
        let continuing =
            row.token == self.focus && self.last_input.is_some_and(|last| now - last < TIMEOUT);
        if !is_search_text(text, continuing) {
            return TypeSelectionResult::Unhandled;
        }
        let key = folded(text);
        let prefix = if continuing {
            folded(&format!("{}{}", self.prefix, key))
        } else {
            key.clone()
        };
        if prefix.len() > MAX_PREFIX_BYTES {
            return TypeSelectionResult::Unchanged;
        }
        let first = current + usize::from(!continuing);
        if let Some((index, token)) = matching_row(rows, first, &prefix, titles) {
            self.matched(prefix, token, now);
            return TypeSelectionResult::Selected(index);
        }
        if continuing
            && self.prefix == key
            && let Some((index, token)) = matching_row(rows, current + 1, &key, titles)
        {
            self.matched(key, token, now);
            return TypeSelectionResult::Selected(index);
        }
        if continuing && text != " " {
            self.last_input = Some(now);
            TypeSelectionResult::Unchanged
        } else {
            self.reset(now);
            TypeSelectionResult::Unhandled
        }
    }

    fn matched(&mut self, prefix: String, token: SharedString, now: Instant) {
        self.prefix = prefix;
        self.focus = token;
        self.last_input = Some(now);
    }
}

fn is_search_text(text: &str, continuing: bool) -> bool {
    !text.is_empty()
        && text.len() <= MAX_PREFIX_BYTES
        && (continuing || !text.starts_with(' '))
        && text.chars().all(|character| {
            character == ' '
                || (!character.is_control()
                    && !character.is_whitespace()
                    && !matches!(character, '\u{e000}'..='\u{f8ff}'))
        })
}

fn folded(text: &str) -> String {
    let folded = CaseMapperBorrowed::new().fold_string(text);
    ComposingNormalizerBorrowed::new_nfc()
        .normalize(&folded)
        .into_owned()
}

fn matching_row(
    rows: &ModelRc<CatalogRow>,
    first: usize,
    prefix: &str,
    titles: TypeSelectionText<'_>,
) -> Option<(usize, SharedString)> {
    let count = rows.row_count();
    (first..first + count).find_map(|offset| {
        let index = offset % count;
        let row = rows.row_data(index)?;
        titles.matches(&row, prefix).then_some((index, row.token))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extends_unicode_prefixes_and_cycles_matches_after_a_pause() {
        use TypeSelectionResult::{Selected, Unchanged, Unhandled};

        let rows = ModelRc::new(slint::VecModel::from(
            ["Archive", "Café First", "Café Second", "Cinema"]
                .into_iter()
                .enumerate()
                .map(|(index, label)| CatalogRow {
                    token: index.to_string().into(),
                    label: label.into(),
                    ..CatalogRow::default()
                })
                .collect::<Vec<_>>(),
        ));
        let mut select = TypeSelection::default();
        let now = Instant::now();
        assert_eq!(
            select.find(&rows, 0, " ", now, TypeSelectionText::Playlist),
            Unhandled
        );
        assert_eq!(
            select.find(&rows, 0, "C", now, TypeSelectionText::Playlist),
            Selected(1)
        );
        assert_eq!(
            select.find(&rows, 1, "AFE\u{301}", now, TypeSelectionText::Playlist),
            Selected(1)
        );
        assert_eq!(
            select.find(&rows, 1, " ", now, TypeSelectionText::Playlist),
            Selected(1)
        );
        assert_eq!(
            select.find(&rows, 1, "s", now, TypeSelectionText::Playlist),
            Selected(2)
        );
        assert_eq!(
            select.find(&rows, 2, "x", now, TypeSelectionText::Playlist),
            Unchanged
        );
        assert_eq!(
            select.find(&rows, 2, "\u{f700}", now, TypeSelectionText::Playlist),
            Unhandled
        );

        let later = now + TIMEOUT;
        assert_eq!(
            select.find(&rows, 2, "c", later, TypeSelectionText::Playlist),
            Selected(3)
        );
        assert_eq!(
            select.find(&rows, 3, "c", later, TypeSelectionText::Playlist),
            Selected(1)
        );
        assert!(select.reset(later));
        assert_eq!(
            select.find(&rows, 1, "x", later, TypeSelectionText::Playlist),
            Unhandled
        );
    }
}
