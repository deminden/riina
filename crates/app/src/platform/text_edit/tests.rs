use super::*;
use slint::ComponentHandle;

slint::slint! {
    #[edition = "1.19"]
    export component Editors inherits Window {
        width: 320px;
        height: 120px;
        in-out property <string> source-text <=> source.text;
        in-out property <string> destination-text <=> destination.text;
        in property <bool> source-read-only;
        in property <bool> source-password;
        callback focus-source;
        callback focus-destination;
        callback focus-popup;
        focus-source => { source.focus(); }
        focus-destination => { destination.focus(); }
        focus-popup => { popup.focus(); }
        source := TextInput {
            x: 5px; y: 5px; width: 250px; height: 30px;
            read-only: root.source-read-only;
            input-type: root.source-password ? password : text;
            text: "Café 🙂";
        }
        destination := TextInput {
            x: 5px; y: 50px; width: 250px; height: 30px;
        }
        popup := FocusScope {}
    }
}

#[test]
fn menu_focus_handoff_preserves_the_text_selection() {
    i_slint_backend_testing::init_no_event_loop();
    let component = Editors::new().unwrap();
    component.show().unwrap();
    let editor = Editor::new(component.window());
    component.invoke_focus_source();
    assert!(editor.perform(Edit::SelectAll, true));

    // Windows retains the focused item while the framed owner handles its menu.
    component
        .window()
        .dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(false));
    assert!(editor.perform(Edit::Copy, false));
    component
        .window()
        .dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(true));

    // The in-client menu takes focus and then restores the same item and range.
    let focus = PopupFocus::capture(component.window()).unwrap();
    component.invoke_focus_popup();
    assert!(!editor.has_text_focus());
    assert!(focus.restore(component.window()));
    assert!(editor.perform(Edit::Copy, true));
    component.invoke_focus_destination();
    assert!(editor.perform(Edit::Paste, true));
    assert_eq!(component.get_destination_text(), "Café 🙂");
}

#[test]
fn edit_menu_uses_the_focused_text_input_and_its_clipboard_and_history() {
    i_slint_backend_testing::init_no_event_loop();
    let component = Editors::new().unwrap();
    component.show().unwrap();
    let editor = Editor::new(component.window());
    assert!(editor.is_live());
    assert!(!editor.perform(Edit::Paste, false));

    component.set_source_read_only(true);
    component.invoke_focus_source();
    assert!(editor.perform(Edit::SelectAll, true));
    assert!(!editor.perform(Edit::Cut, true));
    assert!(!editor.perform(Edit::Delete, false));
    assert!(editor.perform(Edit::Copy, true));
    assert_eq!(component.get_source_text(), "Café 🙂");

    component.invoke_focus_destination();
    assert!(editor.perform(Edit::Paste, true));
    assert_eq!(component.get_destination_text(), "Café 🙂");
    assert!(editor.perform(Edit::Undo, true));
    assert!(component.get_destination_text().is_empty());
    assert!(editor.perform(Edit::Redo, true));
    assert_eq!(component.get_destination_text(), "Café 🙂");
    assert!(!editor.perform(Edit::Delete, true));
    assert!(editor.perform(Edit::SelectAll, true));
    assert!(editor.perform(Edit::Delete, true));
    assert!(component.get_destination_text().is_empty());

    component.hide().unwrap();
    drop(component);
    assert!(!editor.is_live());
    assert!(!editor.perform(Edit::Paste, true));
}

#[test]
fn transformations_use_the_focused_word_or_the_explicit_unicode_selection() {
    i_slint_backend_testing::init_no_event_loop();
    let component = Editors::new().unwrap();
    component.show().unwrap();
    let editor = Editor::new(component.window());
    component.set_source_text("Été déjà".into());
    component.invoke_focus_source();
    let adapter = WindowInner::from_pub(component.window()).window_adapter();
    let item = focused_text(&adapter).unwrap();
    let input = ItemRef::downcast_pin::<TextInput>(item.borrow()).unwrap();

    input.set_selection_offsets(&adapter, &item, 7, 7);
    assert!(editor.transform_text(false, |_| unreachable!()));
    assert_eq!(component.get_source_text(), "Été déjà");
    assert!(editor.transform_text(true, str::to_uppercase));
    assert_eq!(component.get_source_text(), "Été DÉJÀ");

    // Keep an explicit selection inside the word, including its non-ASCII bytes.
    input.set_selection_offsets(&adapter, &item, 6, 9);
    assert!(editor.transform_text(true, str::to_lowercase));
    assert_eq!(component.get_source_text(), "Été déJÀ");
    input.set_selection_offsets(&adapter, &item, 9, 6);
    assert!(editor.transform_text(true, str::to_uppercase));
    assert_eq!(component.get_source_text(), "Été DÉJÀ");

    component.set_source_read_only(true);
    assert!(!editor.transform_text(true, |_| unreachable!()));
    component.invoke_focus_popup();
    assert!(!editor.transform_text(false, |_| unreachable!()));
}

#[test]
fn speech_reads_the_selection_or_all_text_and_excludes_passwords() {
    i_slint_backend_testing::init_no_event_loop();
    let component = Editors::new().unwrap();
    component.show().unwrap();
    let editor = Editor::new(component.window());
    component.set_source_text("Été déjà".into());
    component.invoke_focus_source();
    assert_eq!(editor.text_for_speech().as_deref(), Some("Été déjà"));

    let adapter = WindowInner::from_pub(component.window()).window_adapter();
    let item = focused_text(&adapter).unwrap();
    let input = ItemRef::downcast_pin::<TextInput>(item.borrow()).unwrap();
    input.set_selection_offsets(&adapter, &item, 12, 6);
    component.set_source_read_only(true);
    assert_eq!(editor.text_for_speech().as_deref(), Some("déjà"));

    component.set_source_password(true);
    assert!(editor.text_for_speech().is_none());
    assert!(!editor.transform_text(false, |_| unreachable!()));
    component.set_source_password(false);
    component.set_source_text("  ".into());
    assert!(editor.text_for_speech().is_none());
    component.invoke_focus_popup();
    assert!(editor.text_for_speech().is_none());
}
