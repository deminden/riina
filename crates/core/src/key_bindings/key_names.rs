//! Named keys and the profile spellings that refer to them.

/// A key that profiles and saved shortcuts may spell in more than one way.
/// Each caller maps it to its own vocabulary: profile notation or Slint key
/// names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamedKey {
    Space,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Return,
    Escape,
    PageUp,
    PageDown,
    Backspace,
    Delete,
}

/// Recognise a named key from any accepted spelling, ignoring ASCII case.
pub fn normalized_key_name(value: &str) -> Option<NamedKey> {
    Some(match value.to_ascii_uppercase().as_str() {
        "SPACE" => NamedKey::Space,
        "TAB" => NamedKey::Tab,
        "LEFT" | "LEFTARROW" => NamedKey::Left,
        "RIGHT" | "RIGHTARROW" => NamedKey::Right,
        "UP" | "UPARROW" => NamedKey::Up,
        "DOWN" | "DOWNARROW" => NamedKey::Down,
        "ENTER" | "RETURN" => NamedKey::Return,
        "ESC" | "ESCAPE" => NamedKey::Escape,
        "PGUP" | "PAGEUP" => NamedKey::PageUp,
        "PGDWN" | "PAGEDOWN" => NamedKey::PageDown,
        "BS" | "BACKSPACE" => NamedKey::Backspace,
        "DEL" | "DELETE" => NamedKey::Delete,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{NamedKey, normalized_key_name};

    #[test]
    fn every_alias_names_one_key_in_any_case() {
        for (aliases, key) in [
            (&["SPACE"][..], NamedKey::Space),
            (&["TAB"], NamedKey::Tab),
            (&["LEFT", "LEFTARROW"], NamedKey::Left),
            (&["RIGHT", "RIGHTARROW"], NamedKey::Right),
            (&["UP", "UPARROW"], NamedKey::Up),
            (&["DOWN", "DOWNARROW"], NamedKey::Down),
            (&["ENTER", "RETURN"], NamedKey::Return),
            (&["ESC", "ESCAPE"], NamedKey::Escape),
            (&["PGUP", "PAGEUP"], NamedKey::PageUp),
            (&["PGDWN", "PAGEDOWN"], NamedKey::PageDown),
            (&["BS", "BACKSPACE"], NamedKey::Backspace),
            (&["DEL", "DELETE"], NamedKey::Delete),
        ] {
            for alias in aliases {
                assert_eq!(normalized_key_name(alias), Some(key), "{alias}");
                assert_eq!(
                    normalized_key_name(&alias.to_lowercase()),
                    Some(key),
                    "{alias}"
                );
            }
        }
        for other in ["", "a", "A", "F1", "HOME", "-", "PGDN", "ENTERS"] {
            assert_eq!(normalized_key_name(other), None, "{other}");
        }
    }
}
