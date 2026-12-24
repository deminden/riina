//! Ordered language tokens keep the settings editor and mpv CSV preferences in sync.

mod completion;
pub(crate) use completion::two_letter_code;
#[cfg(test)]
mod editor_tests;

use crate::ui_binding::bind;
use crate::{PreferencesWindow, PreferredLanguageSuggestions};
use slint::{ComponentHandle, ModelRc, SharedString};

fn parse(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

fn model(value: &str) -> ModelRc<SharedString> {
    riina_ui::row_model(
        parse(value)
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    )
}

fn add(value: &str, entry: &str) -> Option<String> {
    let mut tokens = parse(value);
    let mut changed = false;
    for token in entry
        .split(',')
        .map(str::trim)
        .filter(|token| !token.is_empty())
    {
        if tokens
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(token))
        {
            continue;
        }
        tokens.push(token.to_lowercase());
        changed = true;
    }
    changed.then(|| tokens.join(","))
}

fn remove(value: &str, index: i32) -> Option<String> {
    let mut tokens = parse(value);
    let index = usize::try_from(index).ok()?;
    if index >= tokens.len() {
        return None;
    }
    tokens.remove(index);
    Some(tokens.join(","))
}

/// The ordered language list that one of the two token fields edits.
#[derive(Clone, Copy)]
enum Languages {
    Audio,
    Subtitle,
}

impl Languages {
    fn text(self, window: &PreferencesWindow) -> SharedString {
        match self {
            Self::Audio => window.audio_settings().get_audio_preferred_languages(),
            Self::Subtitle => window
                .subtitle_settings()
                .get_subtitle_preferred_languages_text(),
        }
    }

    fn show_tokens(self, window: &PreferencesWindow, value: &str) {
        match self {
            Self::Audio => window
                .audio_settings()
                .set_audio_language_tokens(model(value)),
            Self::Subtitle => window
                .subtitle_settings()
                .set_subtitle_language_tokens(model(value)),
        }
    }

    /// Store an edited list; `None` means that the edit changed nothing.
    fn commit(self, window: &PreferencesWindow, edited: Option<String>) {
        let Some(value) = edited else { return };
        self.show_tokens(window, &value);
        match self {
            Self::Audio => window
                .audio_settings()
                .set_audio_preferred_languages(value.into()),
            Self::Subtitle => window
                .subtitle_settings()
                .set_subtitle_preferred_languages_text(value.into()),
        }
        window.invoke_settings_changed();
    }

    fn add(self, window: &PreferencesWindow, entry: &str) {
        self.commit(window, add(&self.text(window), entry));
    }

    fn remove(self, window: &PreferencesWindow, index: i32) {
        self.commit(window, remove(&self.text(window), index));
    }
}

pub(crate) fn connect(window: &PreferencesWindow) {
    window
        .global::<PreferredLanguageSuggestions>()
        .on_matches(completion::suggestions);
    bind!(
        window(window),
        window,
        on_add_subtitle_language_token,
        [],
        |window, entry| Languages::Subtitle.add(&window, &entry)
    );
    bind!(
        window(window),
        window,
        on_remove_subtitle_language_token,
        [],
        |window, index| Languages::Subtitle.remove(&window, index)
    );
    bind!(
        window(window),
        window,
        on_add_audio_language_token,
        [],
        |window, entry| Languages::Audio.add(&window, &entry)
    );
    bind!(
        window(window),
        window,
        on_remove_audio_language_token,
        [],
        |window, index| Languages::Audio.remove(&window, index)
    );
}

pub(crate) fn install_subtitle(window: &PreferencesWindow, value: &str) {
    Languages::Subtitle.show_tokens(window, value);
}

pub(crate) fn install_audio(window: &PreferencesWindow, value: &str) {
    Languages::Audio.show_tokens(window, value);
}

#[cfg(test)]
mod tests {
    use super::{add, parse, remove};

    #[test]
    fn tokens_keep_preference_order_and_split_pasted_csv() {
        assert_eq!(add("eng", "deu, spa"), Some("eng,deu,spa".into()));
        assert_eq!(parse("eng, deu,spa"), ["eng", "deu", "spa"]);
    }

    #[test]
    fn duplicate_tokens_are_ignored_without_changing_existing_order() {
        assert_eq!(add("eng,deu", "ENG, spa"), Some("eng,deu,spa".into()));
        assert_eq!(add("eng,deu", "ENG"), None);
    }

    #[test]
    fn removing_a_token_keeps_remaining_values_and_rejects_invalid_indices() {
        assert_eq!(remove("eng, deu,spa", 1), Some("eng,spa".into()));
        assert_eq!(remove("eng,deu", -1), None);
        assert_eq!(remove("eng,deu", 2), None);
    }
}
