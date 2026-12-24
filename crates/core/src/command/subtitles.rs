use super::{Command, CommandError, cmd, flag, set};
use crate::{Phase, Playback, Track, TrackKind, valid_path};
use crate::{
    media_reference::same_native_path,
    subtitle_controls::{self, MatchSelection},
};

impl Command {
    pub(super) fn subtitles_args(&self) -> Result<Vec<String>, CommandError> {
        let args = match self {
            Self::MultiplySubtitleScale(factor) if factor.is_finite() && *factor > 0.0 => {
                vec!["multiply".into(), "sub-scale".into(), factor.to_string()]
            }
            Self::SubtitleAssOverride { lane, level } => set(
                match lane {
                    subtitle_controls::SubtitleLane::Primary => "sub-ass-override",
                    subtitle_controls::SubtitleLane::Secondary => "secondary-sub-ass-override",
                },
                level.mpv_value(),
            ),
            Self::AudioDelay(value) | Self::SubtitleDelay(value) if value.is_finite() => set(
                if matches!(self, Self::AudioDelay(_)) {
                    "audio-delay"
                } else {
                    "sub-delay"
                },
                value.to_string(),
            ),
            Self::ToggleSubtitleVisibility => cmd(["cycle", "sub-visibility"]),
            Self::SubtitleFont(font) if subtitle_controls::valid_font_name(font) => {
                set("sub-font", font.clone())
            }
            Self::SubtitlePreferredLanguages(languages)
                if languages.len() <= 256 && !languages.chars().any(char::is_control) =>
            {
                set("slang", languages.clone())
            }
            Self::SubtitleBold(value) => set("sub-bold", flag(*value)),
            Self::SubtitleItalic(value) => set("sub-italic", flag(*value)),
            Self::SubtitleBlur(value) if value.is_finite() && (0.0..=20.0).contains(value) => {
                set("sub-blur", value.to_string())
            }
            Self::SubtitleSpacing(value) if value.is_finite() => {
                set("sub-spacing", value.to_string())
            }
            Self::SubtitleShadowOffset(value) if value.is_finite() && *value >= 0.0 => {
                set("sub-shadow-offset", value.to_string())
            }
            Self::SubtitleTextColor(color)
            | Self::SubtitleBorderColor(color)
            | Self::SubtitleShadowColor(color) => {
                let option = match self {
                    Self::SubtitleTextColor(_) => "sub-color",
                    Self::SubtitleBorderColor(_) => "sub-outline-color",
                    _ => "sub-back-color",
                };
                set(option, color.mpv_value())
            }
            Self::SubtitleOutlineSize(value) if value.is_finite() && *value >= 0.0 => {
                set("sub-outline-size", value.to_string())
            }
            Self::SubtitleBorderStyle(style) => set("sub-border-style", style.mpv_value()),
            Self::SubtitleFontSize(value) if value.is_finite() && *value > 0.0 => {
                set("sub-font-size", value.to_string())
            }
            Self::SubtitleScale(value) if value.is_finite() && (0.0..=100.0).contains(value) => {
                set("sub-scale", value.to_string())
            }
            Self::SecondarySubtitleDelay(value) if value.is_finite() => {
                set("secondary-sub-delay", value.to_string())
            }
            Self::SubtitlePosition(value) | Self::SecondarySubtitlePosition(value)
                if subtitle_controls::SUBTITLE_POSITION_RANGE.contains(value) =>
            {
                set(
                    if matches!(self, Self::SubtitlePosition(_)) {
                        "sub-pos"
                    } else {
                        "secondary-sub-pos"
                    },
                    value.to_string(),
                )
            }
            Self::SubtitleAlignX(alignment) => set("sub-align-x", alignment.mpv_value()),
            Self::SubtitleAlignY(alignment) => set("sub-align-y", alignment.mpv_value()),
            Self::SubtitleScaleWithWindow(enabled) => set("sub-scale-by-window", flag(*enabled)),
            Self::SubtitleMarginX(value) | Self::SubtitleMarginY(value)
                if value.is_finite() && (0.0..=2_000_000_000.0).contains(value) =>
            {
                set(
                    if matches!(self, Self::SubtitleMarginX(_)) {
                        "sub-margin-x"
                    } else {
                        "sub-margin-y"
                    },
                    value.to_string(),
                )
            }
            Self::ToggleSecondarySubtitleVisibility => cmd(["cycle", "secondary-sub-visibility"]),
            Self::AdjustAudioDelay(delta)
            | Self::AdjustSubtitleDelay(delta)
            | Self::AdjustSubtitleScale(delta)
            | Self::AdjustSubtitlePosition(delta)
                if delta.is_finite() =>
            {
                // Apply on the decoder worker's current value; rapid key presses
                // must not reuse a stale value from a coalesced UI snapshot.
                vec![
                    "add".into(),
                    match self {
                        Self::AdjustAudioDelay(_) => "audio-delay",
                        Self::AdjustSubtitleDelay(_) => "sub-delay",
                        Self::AdjustSubtitleScale(_) => "sub-scale",
                        Self::AdjustSubtitlePosition(_) => "sub-pos",
                        _ => unreachable!(),
                    }
                    .into(),
                    delta.to_string(),
                ]
            }
            Self::SubtitleSeek(skip) => {
                // Let the engine resolve selected-track cues and subtitle delay;
                // a UI timestamp search would bypass both timing semantics.
                vec!["sub-seek".into(), skip.to_string()]
            }
            _ => {
                return Err(CommandError::InvalidArgument {
                    what: "The requested value is out of range or non-finite",
                });
            }
        };
        Ok(args)
    }
}

pub(super) fn encoding(encoding: &str) -> Result<Vec<Vec<String>>, CommandError> {
    if !subtitle_controls::SUBTITLE_ENCODING_CHOICES
        .iter()
        .any(|(_, code)| *code == encoding)
    {
        return Err(CommandError::InvalidArgument {
            what: "Unsupported subtitle encoding",
        });
    }
    Ok(vec![set("sub-codepage", encoding)])
}

pub(super) fn load(state: &Playback, intent: &Command) -> Result<Vec<Vec<String>>, CommandError> {
    match intent {
        Command::AddSubtitle(path) => add(state, path),
        Command::AddSubtitlesForMedia { generation, paths } if *generation == state.generation => {
            let mut commands = Vec::new();
            for path in paths {
                commands.extend(add(state, path)?);
            }
            Ok(commands)
        }
        Command::AddSubtitlesWithoutSelection(paths) => add_without_selection(state, paths),
        Command::AddMatchedSubtitles {
            generation,
            paths,
            selection,
        } if *generation == state.generation
            && matches!(
                state.phase,
                Phase::Playing | Phase::Paused | Phase::Buffering | Phase::Seeking
            ) =>
        {
            let mut commands = add_without_selection(state, paths)?;
            if let Some(path) = paths
                .first()
                .filter(|_| *selection == MatchSelection::First)
            {
                if let Some(track) = external_track(state, path) {
                    commands.push(set("sid", track.id.to_string()));
                } else {
                    commands[0][2] = "select".into();
                }
            }
            Ok(commands)
        }
        Command::AddSubtitlesForMedia { .. } | Command::AddMatchedSubtitles { .. } => {
            Ok(Vec::new())
        }
        _ => unreachable!("subtitle load intent required"),
    }
}

/// Write a subtitle lane's track so that mpv always acts on it.
///
/// `sub-reload` selects a track without updating the lane's option, and mpv ignores
/// a write that repeats an option's value. No track has the ID 0, so writing that
/// empties an occupied lane in every case.
pub(super) fn select(state: &Playback, lane: i64, write: Vec<String>) -> Vec<Vec<String>> {
    let occupied = state.tracks.iter().any(|track| {
        track.kind == TrackKind::Sub && track.selected && track.main_selection == Some(lane)
    });
    if !occupied {
        return vec![write];
    }
    let clear = set(&write[1], "0");
    if write[2] == "no" {
        vec![clear]
    } else {
        vec![clear, write]
    }
}

fn external_track<'a>(state: &'a Playback, path: &str) -> Option<&'a Track> {
    state.tracks.iter().find(|track| {
        track.kind == TrackKind::Sub
            && track
                .external_filename
                .as_deref()
                .is_some_and(|existing| same_native_path(existing, path))
    })
}

pub(super) fn add(state: &Playback, path: &str) -> Result<Vec<Vec<String>>, CommandError> {
    if !valid_path(path) {
        return Err(CommandError::InvalidArgument {
            what: "Invalid subtitle path",
        });
    }
    // Reload an existing external file to avoid duplicate tracks, as IINA does.
    Ok(if let Some(track) = external_track(state, path) {
        vec![vec!["sub-reload".into(), track.id.to_string()]]
    } else {
        vec![cmd(["sub-add", path])]
    })
}

pub(super) fn add_without_selection(
    state: &Playback,
    paths: &[String],
) -> Result<Vec<Vec<String>>, CommandError> {
    const MAX_SUBTITLES_PER_SCAN: usize = 64;
    if paths.len() > MAX_SUBTITLES_PER_SCAN {
        return Err(CommandError::InvalidArgument {
            what: "Subtitle search returned too many matching files",
        });
    }
    let mut added = Vec::<&str>::new();
    let mut commands = Vec::new();
    for path in paths {
        if !valid_path(path) {
            return Err(CommandError::InvalidArgument {
                what: "Invalid subtitle path",
            });
        }
        let exists = external_track(state, path).is_some()
            || added
                .iter()
                .any(|existing| same_native_path(existing, path));
        if !exists {
            added.push(path);
            commands.push(vec!["sub-add".into(), path.clone(), "auto".into()]);
        }
    }
    Ok(commands)
}
