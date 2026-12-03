//! Standard AppKit Edit and Transformations commands.

use super::{Edit, MenuLabels};
use objc2::{runtime::Sel, sel};
use objc2_app_kit::NSEventModifierFlags as Modifiers;
use objc2_foundation::NSString;

pub(super) struct Command {
    pub(super) action: Action,
    pub(super) title: fn(&MenuLabels) -> &str,
    pub(super) selector: fn() -> Sel,
    pub(super) shortcut: &'static str,
    pub(super) modifiers: Modifiers,
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    Edit(Edit),
    Transform(Case),
    StartSpeech,
    StopSpeech,
}

#[derive(Clone, Copy)]
pub(super) enum Case {
    Upper,
    Lower,
    Capitalized,
}

impl Case {
    pub(super) fn transform(self, text: &str) -> String {
        let text = NSString::from_str(text);
        match self {
            Self::Upper => text.localizedUppercaseString(),
            Self::Lower => text.localizedLowercaseString(),
            Self::Capitalized => text.localizedCapitalizedString(),
        }
        .to_string()
    }
}

pub(super) const COMMANDS: &[Command] = &[
    Command {
        action: Action::Edit(Edit::Undo),
        title: |labels| &labels.undo,
        selector: || sel!(undo:),
        shortcut: "z",
        modifiers: Modifiers::Command,
    },
    Command {
        action: Action::Edit(Edit::Redo),
        title: |labels| &labels.redo,
        selector: || sel!(redo:),
        shortcut: "z",
        modifiers: Modifiers::Command.union(Modifiers::Shift),
    },
    Command {
        action: Action::Edit(Edit::Cut),
        title: |labels| &labels.cut,
        selector: || sel!(cut:),
        shortcut: "x",
        modifiers: Modifiers::Command,
    },
    Command {
        action: Action::Edit(Edit::Copy),
        title: |labels| &labels.copy,
        selector: || sel!(copy:),
        shortcut: "c",
        modifiers: Modifiers::Command,
    },
    Command {
        action: Action::Edit(Edit::Paste),
        title: |labels| &labels.paste,
        selector: || sel!(paste:),
        shortcut: "v",
        modifiers: Modifiers::Command,
    },
    Command {
        action: Action::Edit(Edit::Delete),
        title: |labels| &labels.delete,
        selector: || sel!(delete:),
        shortcut: "\u{8}",
        modifiers: Modifiers::empty(),
    },
    Command {
        action: Action::Edit(Edit::SelectAll),
        title: |labels| &labels.select_all,
        selector: || sel!(selectAll:),
        shortcut: "a",
        modifiers: Modifiers::Command,
    },
];

pub(super) const TRANSFORMATION_COMMANDS: &[Command] = &[
    Command {
        action: Action::Transform(Case::Upper),
        title: |labels| &labels.uppercase,
        selector: || sel!(uppercaseWord:),
        shortcut: "",
        modifiers: Modifiers::empty(),
    },
    Command {
        action: Action::Transform(Case::Lower),
        title: |labels| &labels.lowercase,
        selector: || sel!(lowercaseWord:),
        shortcut: "",
        modifiers: Modifiers::empty(),
    },
    Command {
        action: Action::Transform(Case::Capitalized),
        title: |labels| &labels.capitalize,
        selector: || sel!(capitalizeWord:),
        shortcut: "",
        modifiers: Modifiers::empty(),
    },
];

pub(super) const SPEECH_COMMANDS: &[Command] = &[
    Command {
        action: Action::StartSpeech,
        title: |labels| &labels.start_speaking,
        selector: || sel!(startSpeaking:),
        shortcut: "",
        modifiers: Modifiers::empty(),
    },
    Command {
        action: Action::StopSpeech,
        title: |labels| &labels.stop_speaking,
        selector: || sel!(stopSpeaking:),
        shortcut: "",
        modifiers: Modifiers::empty(),
    },
];

pub(super) fn command_at(index: usize) -> Option<&'static Command> {
    [COMMANDS, TRANSFORMATION_COMMANDS, SPEECH_COMMANDS]
        .into_iter()
        .flatten()
        .nth(index)
}
