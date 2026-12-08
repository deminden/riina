//! Modifier keys that change how a click or arrow key selects list rows.

/// `add` keeps the existing selection (Command or Control); `range` extends
/// it from the anchor (Shift).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SelectionKeys {
    pub(crate) add: bool,
    pub(crate) range: bool,
}

impl SelectionKeys {
    pub(crate) const PLAIN: Self = Self {
        add: false,
        range: false,
    };
}
