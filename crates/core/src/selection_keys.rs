//! Modifier keys that change how a click or arrow key selects list rows.

/// `add` keeps the existing selection (Command or Control); `range` extends
/// it from the anchor (Shift).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectionKeys {
    pub add: bool,
    pub range: bool,
}

impl SelectionKeys {
    pub const PLAIN: Self = Self {
        add: false,
        range: false,
    };
}
