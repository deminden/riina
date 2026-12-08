//! Portable parser for user-editable mpv key mapping profiles.
use crate::PreferenceError;

mod action_error;
pub use action_error::InputActionError;

mod mpv_input;
pub(crate) use mpv_input::mpv_action_native_commands;
pub use mpv_input::{
    InputCommand, mpv_action_commands, mpv_command_prefix_len, mpv_command_suppresses_osd,
    parse_mpv_input,
};

mod builder;
pub use builder::build_action;

mod plugin_keys;
pub use plugin_keys::normalize_mpv_key;

mod key_names;
pub use key_names::{NamedKey, normalized_key_name};

use std::fmt;

pub const SCRIPT_KEY_LIMIT: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MpvInputOwner {
    Console,
    Statistics,
}

pub(crate) fn script_keypresses(keys: &[String]) -> Result<Vec<Vec<String>>, crate::CommandError> {
    if keys.is_empty()
        || keys.len() > SCRIPT_KEY_LIMIT
        || keys
            .iter()
            .any(|key| key.is_empty() || key.len() > 64 || key.contains('\0'))
    {
        return Err(crate::CommandError::InvalidArgument {
            what: "Invalid mpv script input",
        });
    }
    Ok(keys
        .iter()
        .map(|key| vec!["keypress".into(), key.clone()])
        .collect())
}

const APP_DIRECTIVE: &str = "#@iina";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Mpv,
    Riina,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapping {
    pub key: String,
    pub action: String,
    pub kind: ActionKind,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub current_profile: String,
    pub use_system_media_controls: bool,
    pub display_raw_values: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            current_profile: "IINA Default".into(),
            use_system_media_controls: true,
            display_raw_values: false,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), PreferenceError> {
        let profile = self.current_profile.as_str();
        if profile.trim().is_empty()
            || profile.len() > 120
            || profile.trim() != profile
            || profile.chars().any(|character| {
                character.is_control()
                    || matches!(
                        character,
                        '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
                    )
            })
        {
            return Err(PreferenceError::new(
                "key_bindings",
                "Invalid input profile name",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    line: usize,
    reason: &'static str,
}

impl ParseError {
    pub const fn line(&self) -> usize {
        self.line
    }

    pub const fn reason(&self) -> &'static str {
        self.reason
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid key mapping on line {}: {}",
            self.line, self.reason
        )
    }
}

impl std::error::Error for ParseError {}

pub fn parse(input: &str) -> Result<Vec<Mapping>, ParseError> {
    input
        .lines()
        .enumerate()
        .filter_map(|(line_index, line)| {
            let line_number = line_index + 1;
            let mut line = line.trim();
            if line.is_empty() {
                return None;
            }

            let kind = if let Some(directive) = line.strip_prefix(APP_DIRECTIVE) {
                line = directive.trim_start();
                ActionKind::Riina
            } else if line.starts_with('#') {
                return None;
            } else {
                ActionKind::Mpv
            };

            let (mapping, comment) = match line.split_once('#') {
                Some((mapping, comment)) => (mapping.trim_end(), Some(comment.trim().to_owned())),
                None => (line, None),
            };
            let Some((key, action)) = mapping.split_once(char::is_whitespace) else {
                return Some(Err(ParseError {
                    line: line_number,
                    reason: "expected a key followed by an action",
                }));
            };
            let key = key.trim();
            let action = action.trim();
            if key.is_empty() || action.is_empty() {
                return Some(Err(ParseError {
                    line: line_number,
                    reason: "key and action must not be empty",
                }));
            }

            Some(Ok(Mapping {
                key: key.to_owned(),
                action: action.to_owned(),
                kind,
                comment: comment.filter(|value| !value.is_empty()),
            }))
        })
        .collect()
}

pub fn serialize(mappings: &[Mapping]) -> Result<String, ParseError> {
    let mut output = String::from("# Generated by riina\n\n");
    for (index, mapping) in mappings.iter().enumerate() {
        if mapping.key.trim().is_empty()
            || mapping.action.trim().is_empty()
            || mapping.key.contains(['\n', '\r', '#'])
            || mapping.action.contains(['\n', '\r'])
            || mapping
                .comment
                .as_ref()
                .is_some_and(|comment| comment.contains(['\n', '\r']))
        {
            return Err(ParseError {
                line: index + 1,
                reason: "mapping fields contain an unsupported value",
            });
        }

        if mapping.kind == ActionKind::Riina {
            output.push_str(APP_DIRECTIVE);
            output.push(' ');
        }
        output.push_str(mapping.key.trim());
        output.push(' ');
        output.push_str(mapping.action.trim());
        if let Some(comment) = mapping
            .comment
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            output.push_str("   #");
            output.push_str(comment.trim());
        }
        output.push('\n');
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_application_directives_with_comments() {
        let mappings = parse(
            "# profile note\nSPACE cycle pause\n#@iina Meta+3 fit-to-screen # fit the player\n",
        )
        .unwrap();
        assert_eq!(mappings.len(), 2);
        assert_eq!(mappings[0].kind, ActionKind::Mpv);
        assert_eq!(mappings[0].action, "cycle pause");
        assert_eq!(mappings[1].kind, ActionKind::Riina);
        assert_eq!(mappings[1].key, "Meta+3");
        assert_eq!(mappings[1].comment.as_deref(), Some("fit the player"));
    }

    #[test]
    fn serialization_round_trips_order_and_action_kinds() {
        let mappings = vec![
            Mapping {
                key: "SPACE".into(),
                action: "cycle pause".into(),
                kind: ActionKind::Mpv,
                comment: Some("play or pause".into()),
            },
            Mapping {
                key: "Meta+3".into(),
                action: "fit-to-screen".into(),
                kind: ActionKind::Riina,
                comment: None,
            },
        ];
        let encoded = serialize(&mappings).unwrap();
        assert_eq!(parse(&encoded).unwrap(), mappings);
    }

    #[test]
    fn rejects_incomplete_and_multiline_mappings() {
        assert_eq!(parse("SPACE").unwrap_err().line(), 1);
        let invalid = Mapping {
            key: "SPACE".into(),
            action: "cycle pause\nSTOP quit".into(),
            kind: ActionKind::Mpv,
            comment: None,
        };
        assert!(serialize(&[invalid]).is_err());
    }

    #[test]
    fn settings_match_reference_defaults_and_reject_unsafe_profile_names() {
        let settings = Settings::default();
        assert_eq!(settings.current_profile, "IINA Default");
        assert!(settings.use_system_media_controls);
        assert!(!settings.display_raw_values);
        assert!(
            Settings {
                current_profile: "../external".into(),
                ..settings
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn key_binding_commands_cannot_launch_external_processes() {
        assert!(mpv_action_commands("run calc.exe").is_err());
        assert!(mpv_action_commands("subprocess calc.exe").is_err());
        assert_eq!(
            mpv_action_commands("seek 5; show-text 'safe; value'").unwrap(),
            [vec!["seek", "5"], vec!["show-text", "safe; value"],]
        );
    }
}
