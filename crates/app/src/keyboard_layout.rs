//! Shortcuts follow the physical key when the active layout types another script.
//!
//! Like IINA, Riina reads a letter that is not ASCII as the key's US character.
//! Text fields and mpv scripts keep receiving the letter that was typed.
use slint::winit_030::{
    EventResult, WinitWindowAccessor,
    winit::{
        event::{ElementState, KeyEvent, WindowEvent},
        keyboard::{Key, KeyCode, ModifiersState, PhysicalKey},
        platform::modifier_supplement::KeyEventExtModifierSupplement,
        window::WindowId,
    },
};
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::HashSet,
};

thread_local! {
    static MODIFIERS: Cell<ModifiersState> = const { Cell::new(ModifiersState::empty()) };
    /// The right Alt key types letters in layouts where it is AltGr.
    static RIGHT_ALT: Cell<bool> = const { Cell::new(false) };
    /// What the key of the current event types on a US keyboard, when that differs.
    static US_KEY: Cell<Option<char>> = const { Cell::new(None) };
    /// Windows that offer a key to scripts and plugins before their own shortcuts.
    static ROUTED: RefCell<HashSet<WindowId>> = RefCell::default();
}

/// Observe an event before any window receives it.
pub(crate) fn window_event(
    id: WindowId,
    window: Option<&slint::Window>,
    event: &WindowEvent,
) -> EventResult {
    match event {
        WindowEvent::ModifiersChanged(modifiers) => MODIFIERS.set(modifiers.state()),
        WindowEvent::KeyboardInput { event, .. } => {
            if event.physical_key == PhysicalKey::Code(KeyCode::AltRight) {
                RIGHT_ALT.set(event.state == ElementState::Pressed);
            }
            US_KEY.set(us_key(event));
        }
        WindowEvent::Focused(false) => RIGHT_ALT.set(false),
        WindowEvent::Destroyed => {
            ROUTED.with_borrow_mut(|windows| windows.remove(&id));
        }
        _ => {}
    }
    match window {
        Some(window) if !ROUTED.with_borrow(|windows| windows.contains(&id)) => {
            deliver(window, event)
        }
        _ => EventResult::Propagate,
    }
}

/// Let a window route its keys first. It calls `deliver` for those left over.
pub(crate) fn route_first(window: &slint::Window, event: &WindowEvent) {
    if matches!(event, WindowEvent::Focused(true))
        && let Some(id) = window.with_winit_window(|window| window.id())
    {
        ROUTED.with_borrow_mut(|windows| windows.insert(id));
    }
}

/// Pass a shortcut with Ctrl or the platform key on as the US character.
/// Such a key never types text, so menus and text fields both understand it.
pub(crate) fn deliver(window: &slint::Window, event: &WindowEvent) -> EventResult {
    let WindowEvent::KeyboardInput {
        event,
        is_synthetic: false,
        ..
    } = event
    else {
        return EventResult::Propagate;
    };
    let Some(key) = US_KEY.get().filter(|_| {
        MODIFIERS
            .get()
            .intersects(ModifiersState::CONTROL | ModifiersState::SUPER)
    }) else {
        return EventResult::Propagate;
    };
    let text = key.into();
    use slint::platform::WindowEvent as Input;
    window.dispatch_event(match event.state {
        ElementState::Pressed if event.repeat => Input::KeyPressRepeated { text },
        ElementState::Pressed => Input::KeyPressed { text },
        ElementState::Released => Input::KeyReleased { text },
    });
    EventResult::PreventDefault
}

/// The text by which shortcuts know the key that typed `text`.
pub(crate) fn shortcut_text(text: &str) -> Cow<'_, str> {
    match US_KEY.get() {
        Some(key) if types_another_script(text) => Cow::Owned(key.into()),
        _ => Cow::Borrowed(text),
    }
}

/// The key by which shortcuts know an event.
///
/// Many layouts give Ctrl+Alt no character because it equals AltGr.
pub(crate) fn shortcut_key(event: &KeyEvent) -> Key {
    let modifiers = MODIFIERS.get();
    match &event.logical_key {
        Key::Unidentified(_) | Key::Dead(_) if modifiers.control_key() && modifiers.alt_key() => {
            event.key_without_modifiers()
        }
        key => key.clone(),
    }
}

fn us_key(event: &KeyEvent) -> Option<char> {
    let modifiers = MODIFIERS.get();
    let (Key::Character(text), PhysicalKey::Code(code)) = (shortcut_key(event), event.physical_key)
    else {
        return None;
    };
    // winit reports AltGr without the Alt modifier. Its letters are typed text.
    let alt_gr = RIGHT_ALT.get() && !modifiers.alt_key();
    (!alt_gr && types_another_script(&text))
        .then(|| us_character(code, modifiers.shift_key()))
        .flatten()
}

fn types_another_script(text: &str) -> bool {
    let mut characters = text.chars();
    // Slint names its special keys with private-use characters.
    let named = |character: char| ('\u{e000}'..='\u{f8ff}').contains(&character);
    characters
        .next()
        .is_some_and(|first| !first.is_ascii() && !first.is_control() && !named(first))
        && characters.next().is_none()
}

fn us_character(code: KeyCode, shift: bool) -> Option<char> {
    let (plain, shifted) = match code {
        KeyCode::KeyA => ('a', 'A'),
        KeyCode::KeyB => ('b', 'B'),
        KeyCode::KeyC => ('c', 'C'),
        KeyCode::KeyD => ('d', 'D'),
        KeyCode::KeyE => ('e', 'E'),
        KeyCode::KeyF => ('f', 'F'),
        KeyCode::KeyG => ('g', 'G'),
        KeyCode::KeyH => ('h', 'H'),
        KeyCode::KeyI => ('i', 'I'),
        KeyCode::KeyJ => ('j', 'J'),
        KeyCode::KeyK => ('k', 'K'),
        KeyCode::KeyL => ('l', 'L'),
        KeyCode::KeyM => ('m', 'M'),
        KeyCode::KeyN => ('n', 'N'),
        KeyCode::KeyO => ('o', 'O'),
        KeyCode::KeyP => ('p', 'P'),
        KeyCode::KeyQ => ('q', 'Q'),
        KeyCode::KeyR => ('r', 'R'),
        KeyCode::KeyS => ('s', 'S'),
        KeyCode::KeyT => ('t', 'T'),
        KeyCode::KeyU => ('u', 'U'),
        KeyCode::KeyV => ('v', 'V'),
        KeyCode::KeyW => ('w', 'W'),
        KeyCode::KeyX => ('x', 'X'),
        KeyCode::KeyY => ('y', 'Y'),
        KeyCode::KeyZ => ('z', 'Z'),
        KeyCode::Digit1 => ('1', '!'),
        KeyCode::Digit2 => ('2', '@'),
        KeyCode::Digit3 => ('3', '#'),
        KeyCode::Digit4 => ('4', '$'),
        KeyCode::Digit5 => ('5', '%'),
        KeyCode::Digit6 => ('6', '^'),
        KeyCode::Digit7 => ('7', '&'),
        KeyCode::Digit8 => ('8', '*'),
        KeyCode::Digit9 => ('9', '('),
        KeyCode::Digit0 => ('0', ')'),
        KeyCode::Backquote => ('`', '~'),
        KeyCode::Minus => ('-', '_'),
        KeyCode::Equal => ('=', '+'),
        KeyCode::BracketLeft => ('[', '{'),
        KeyCode::BracketRight => (']', '}'),
        KeyCode::Backslash => ('\\', '|'),
        KeyCode::Semicolon => (';', ':'),
        KeyCode::Quote => ('\'', '"'),
        KeyCode::Comma => (',', '<'),
        KeyCode::Period => ('.', '>'),
        KeyCode::Slash => ('/', '?'),
        _ => return None,
    };
    Some(if shift { shifted } else { plain })
}

/// Act as if the key of the current event types `key` on a US keyboard.
#[cfg(test)]
pub(crate) fn set_us_key(key: Option<char>) {
    US_KEY.set(key);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_letters_of_another_script_are_read_by_their_physical_key() {
        for text in ["а", "Ж", "ö", "ש", "٣"] {
            assert!(types_another_script(text), "{text}");
        }
        let arrow = slint::SharedString::from(slint::platform::Key::LeftArrow);
        for text in [
            "a",
            ".",
            "+",
            " ",
            "",
            "\u{1b}",
            "ab",
            "Escape",
            arrow.as_str(),
        ] {
            assert!(!types_another_script(text), "{text:?}");
        }
    }

    #[test]
    fn a_us_character_follows_shift() {
        assert_eq!(us_character(KeyCode::KeyF, false), Some('f'));
        assert_eq!(us_character(KeyCode::KeyF, true), Some('F'));
        assert_eq!(us_character(KeyCode::BracketLeft, true), Some('{'));
        assert_eq!(us_character(KeyCode::Enter, false), None);
    }

    #[test]
    fn typed_text_is_replaced_only_while_its_key_event_is_handled() {
        assert_eq!(shortcut_text("а"), "а");
        set_us_key(Some('f'));
        assert_eq!(shortcut_text("а"), "f");
        assert_eq!(shortcut_text("a"), "a");
        set_us_key(None);
    }
}
