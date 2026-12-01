use super::{Command, CommandError, cmd, flag, set};
use crate::{audio_equalizer, audio_preferences::LiveOption};

impl Command {
    pub(super) fn audio_args(&self) -> Result<Vec<String>, CommandError> {
        let args = match self {
            Self::Volume(value) | Self::RestoreVolume(value)
                if value.is_finite() && (0.0..=200.0).contains(value) =>
            {
                set("volume", value.to_string())
            }
            Self::AudioDevice(name) if !name.is_empty() && !name.contains('\0') => {
                set("audio-device", name.clone())
            }
            Self::AudioDevice(_) => {
                return Err(CommandError::InvalidArgument {
                    what: "The audio device name is empty or contains a NUL byte",
                });
            }
            Self::ToggleMute => cmd(["cycle", "mute"]),
            Self::SetMuted(muted) => set("mute", flag(*muted)),
            _ => {
                return Err(CommandError::InvalidArgument {
                    what: "The requested value is out of range or non-finite",
                });
            }
        };
        Ok(args)
    }
}

pub(super) fn equalizer(gains: &[f64; 10]) -> Result<Vec<String>, CommandError> {
    let filter = audio_equalizer::lavfi_filter(gains).map_err(CommandError::AudioEqualizer)?;
    Ok(match filter {
        // mpv replaces a filter with the same label in its existing position.
        Some(filter) => vec!["af".into(), "add".into(), filter],
        // An earlier queued edit may have installed the filter since the last observation.
        None => vec![
            "af".into(),
            "remove".into(),
            format!("@{}", audio_equalizer::FILTER_LABEL),
        ],
    })
}

pub(super) fn options(options: &[LiveOption]) -> Result<Vec<Vec<String>>, CommandError> {
    let mut commands = Vec::new();
    for option in options {
        let values = option.engine_values().map_err(CommandError::Preference)?;
        commands.extend(values.into_iter().map(|(key, value)| set(key, value)));
    }
    Ok(commands)
}

pub(super) fn adjust_volume(delta: f64, boost: bool) -> Result<Vec<Vec<String>>, CommandError> {
    if !delta.is_finite() {
        return Err(CommandError::InvalidArgument {
            what: "The volume adjustment must be finite",
        });
    }
    Ok(volume_adjustment(delta, boost))
}

pub(super) fn volume_adjustment(delta: f64, boost: bool) -> Vec<Vec<String>> {
    // Native add clamps against the active range and uses the engine's current
    // volume. A zero adjustment also clamps when the user turns boost off.
    vec![
        set("volume-max", if boost { "200" } else { "100" }),
        vec!["add".into(), "volume".into(), delta.to_string()],
    ]
}
