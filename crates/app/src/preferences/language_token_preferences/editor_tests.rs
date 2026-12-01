use super::{apply_audio, apply_subtitle, connect};
use crate::{AudioSettingsState, PreferencesWindow, SubtitleSettingsState};
use i_slint_backend_testing::ElementHandle;
use slint::{
    ComponentHandle, LogicalSize, Model,
    platform::{Key, PointerEventButton, WindowEvent},
};
use std::error::Error;

fn find(window: &PreferencesWindow, label: &str) -> Option<ElementHandle> {
    ElementHandle::find_by_accessible_label(window, label).next()
}

fn key(window: &PreferencesWindow, text: slint::SharedString) {
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    slint::platform::update_timers_and_animations();
}

fn type_text(window: &PreferencesWindow, text: &str) {
    for letter in text.chars() {
        key(window, letter.to_string().into());
    }
}

#[test]
fn audio_and_subtitle_suggestions_keep_focus_and_commit_to_their_own_preferences()
-> Result<(), Box<dyn Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let settings = PreferencesWindow::new()?;
    connect(&settings);
    settings.set_disable_animations(true);
    let viewport = LogicalSize::new(650.0, 480.0);
    settings.window().set_size(viewport);
    settings.show()?;
    apply_audio(&settings, "eng,deu".into());
    apply_subtitle(&settings, "eng".into());
    settings.set_selected_pane(3);
    settings.invoke_reveal_audio_section(2);

    let editor = find(&settings, "Add a preferred language code").ok_or("Audio editor missing")?;
    editor.mock_single_click(PointerEventButton::Left);
    type_text(&settings, "Jap");
    assert!(find(&settings, "Japanese (ja)").is_some());
    key(&settings, Key::DownArrow.into());
    key(&settings, Key::DownArrow.into());
    key(&settings, Key::Return.into());

    let audio = settings.global::<AudioSettingsState>();
    assert_eq!(audio.get_audio_preferred_languages(), "eng,deu,jpn");
    assert!(find(&settings, "Japanese (ja)").is_none());
    type_text(&settings, "jap");
    assert!(find(&settings, "Japanese (ja)").is_some());
    assert!(find(&settings, "Japanese (jpn)").is_none());
    key(&settings, Key::Escape.into());
    assert!(find(&settings, "Japanese (ja)").is_none());
    key(&settings, Key::Return.into());
    assert_eq!(audio.get_audio_preferred_languages(), "eng,deu,jpn,jap");

    // Keep the editor visible while leaving less room below than the suggestion list needs.
    let target_top = viewport.height - editor.size().height - 64.0;
    settings.set_audio_scroll_position(
        settings.get_audio_scroll_position() + target_top - editor.absolute_position().y,
    );
    type_text(&settings, "s");
    let list =
        find(&settings, "Preferred language suggestions").ok_or("Missing suggestion list")?;
    let list_bottom = list.absolute_position().y + list.size().height;
    assert!(list_bottom <= editor.absolute_position().y);
    let final_row = super::completion::suggestions("s".into(), audio.get_audio_language_tokens())
        .iter()
        .last()
        .ok_or("No language names starting with S")?;
    key(&settings, Key::UpArrow.into());
    let last = find(&settings, &final_row.label).ok_or("Missing final suggestion")?;
    assert!(last.absolute_position().y + last.size().height <= list_bottom);

    settings.set_selected_pane(4);
    settings.invoke_reveal_subtitle_section(5);
    let editor =
        find(&settings, "Add a preferred language code").ok_or("Subtitle editor missing")?;
    editor.mock_single_click(PointerEventButton::Left);
    type_text(&settings, "VALEN");
    let suggestion = find(&settings, "Catalan (cat)").ok_or("Alternate name did not match")?;
    suggestion.mock_single_click(PointerEventButton::Left);
    assert!(find(&settings, "Catalan (cat)").is_none());
    assert_eq!(
        settings
            .global::<SubtitleSettingsState>()
            .get_subtitle_preferred_languages_text(),
        "eng,cat"
    );
    assert_eq!(audio.get_audio_preferred_languages(), "eng,deu,jpn,jap");
    settings.hide()?;
    Ok(())
}
