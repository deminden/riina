//! File and playlist repeat policy.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopMode {
    Off,
    File,
    Playlist,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DefaultRepeatMode {
    #[default]
    Playlist,
    File,
}

crate::indexed_enum!(DefaultRepeatMode, default_repeat_mode_positions: Playlist, File);

impl DefaultRepeatMode {
    pub const fn loop_mode(self) -> LoopMode {
        match self {
            Self::Playlist => LoopMode::Playlist,
            Self::File => LoopMode::File,
        }
    }
}
impl LoopMode {
    pub(crate) fn observed(file: Option<&str>, playlist: Option<&str>) -> Self {
        let finite = |value: &str| value.parse::<i64>().is_ok_and(|count| count != 0);
        if file.is_some_and(|value| value == "inf" || finite(value)) {
            Self::File
        } else if playlist.is_some_and(|value| matches!(value, "inf" | "force") || finite(value)) {
            Self::Playlist
        } else {
            Self::Off
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::File => "File",
            Self::Playlist => "Playlist",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::File,
            Self::File => Self::Playlist,
            Self::Playlist => Self::Off,
        }
    }
}
