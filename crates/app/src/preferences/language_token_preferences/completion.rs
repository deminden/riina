//! English ISO language names are independent of the system's track-label locale.

use crate::PreferredLanguageSuggestion;
use slint::{Model, ModelRc, SharedString};
use std::sync::OnceLock;

struct Language {
    codes: Vec<&'static str>,
    title: &'static str,
    prefixes: Vec<String>,
}

fn catalog() -> &'static [Language] {
    static CATALOG: OnceLock<Vec<Language>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut languages: Vec<_> = include_str!("iso-639.txt")
            .lines()
            .filter_map(|line| {
                let (codes, names) = line.rsplit_once('|')?;
                let mut codes: Vec<_> = codes.split('|').filter(|code| !code.is_empty()).collect();
                codes.sort_unstable();
                let mut names = names.split(';').map(str::trim);
                let title = names.next()?;
                let prefixes = std::iter::once(title)
                    .chain(names)
                    .map(str::to_lowercase)
                    .collect();
                Some(Language {
                    codes,
                    title,
                    prefixes,
                })
            })
            .collect();
        languages.sort_unstable_by(|left, right| left.prefixes[0].cmp(&right.prefixes[0]));
        languages
    })
}

/// The ISO 639-1 form of a saved two- or three-letter code, for services that need it.
pub(crate) fn two_letter_code(code: &str) -> Option<&'static str> {
    let language = catalog().iter().find(|language| {
        language
            .codes
            .iter()
            .any(|known| known.eq_ignore_ascii_case(code))
    })?;
    language.codes.iter().copied().find(|code| code.len() == 2)
}

pub(super) fn suggestions(
    query: SharedString,
    saved: ModelRc<SharedString>,
) -> ModelRc<PreferredLanguageSuggestion> {
    let query = query.trim().to_lowercase();
    let mut matches = Vec::new();
    if !query.is_empty() {
        let saved: Vec<_> = saved.iter().collect();
        for language in catalog() {
            if language
                .prefixes
                .iter()
                .any(|name| name.starts_with(&query))
            {
                matches.extend(
                    language
                        .codes
                        .iter()
                        .filter(|code| !saved.iter().any(|token| token.eq_ignore_ascii_case(code)))
                        .map(|&code| PreferredLanguageSuggestion {
                            code: code.into(),
                            label: format!("{} ({code})", language.title).into(),
                        }),
                );
            }
        }
    }
    riina_ui::row_model(matches)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_covers_the_pinned_two_and_three_letter_codes() {
        let codes: HashSet<_> = catalog()
            .iter()
            .flat_map(|language| &language.codes)
            .collect();
        assert_eq!(codes.len(), 689);
        for code in ["bh", "bih", "af", "afr", "de", "deu", "ger", "zho"] {
            assert!(codes.contains(&code));
        }
        assert_eq!(
            catalog()
                .iter()
                .map(|language| language.codes.len())
                .sum::<usize>(),
            689
        );
    }

    #[test]
    fn aliases_match_by_prefix_and_only_saved_codes_are_excluded() {
        let saved = riina_ui::row_model(vec!["CA".into()]);
        let matches = suggestions("  vaLeN ".into(), saved);
        let labels: Vec<_> = matches.iter().map(|entry| entry.label).collect();
        assert_eq!(labels, ["Catalan (cat)"]);
        let modern_greek = suggestions("Greek, M".into(), ModelRc::default());
        let codes: Vec<_> = modern_greek.iter().map(|entry| entry.code).collect();
        assert_eq!(codes, ["el", "ell", "gre"]);

        for query in ["", "  ", "jp,jpn", "panese"] {
            assert_eq!(suggestions(query.into(), ModelRc::default()).row_count(), 0);
        }
    }
}
