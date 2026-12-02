use riina_core::{Preferences, crop, video_controls};
use riina_ui::PlaybackMenuOptions;
use slint::{ModelRc, SharedString, VecModel};

pub(super) fn shortcuts(name: &str) -> Result<Vec<crate::MenuShortcutRow>, String> {
    use crate::key_binding_preferences::{Bindings, mappings_for, menu_shortcut_rows};

    let mappings = Bindings::new(mappings_for(name)?);
    Ok(menu_shortcut_rows(&mappings))
}

pub(super) fn from_profile(preferences: &Preferences) -> PlaybackMenuOptions {
    use crate::windows::video_filter_window::saved_filter_rows;

    PlaybackMenuOptions {
        aspects: labels(&video_controls::ASPECT_MENU_PRESETS),
        crops: labels(&crop::MENU_LABELS),
        subtitle_encodings: crate::subtitle_other_preferences::encoding_menu_options(),
        video_filters: model(saved_filter_rows(&preferences.video_filters.saved, &[])),
        audio_filters: model(saved_filter_rows(&preferences.audio_filters.saved, &[])),
    }
}

fn labels(values: &[&str]) -> ModelRc<SharedString> {
    model(values.iter().map(|value| (*value).into()).collect())
}

fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(rows))
}
