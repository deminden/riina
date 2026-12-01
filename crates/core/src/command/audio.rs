use super::{Command, CommandError, cmd, flag, set};
use crate::{
    Phase, Playback, audio_equalizer,
    audio_preferences::{LiveOption, device_alias},
};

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

pub(super) fn options(
    options: &[LiveOption],
    state: &Playback,
) -> Result<Vec<Vec<String>>, CommandError> {
    let mut commands = Vec::new();
    for option in options {
        if let LiveOption::PreferredDevice(device) = option {
            commands.extend(device_commands(
                preferred_device(&device.name, state)?,
                state,
            ));
            continue;
        }
        let values = option.engine_values().map_err(CommandError::Preference)?;
        commands.extend(values.into_iter().map(|(key, value)| set(key, value)));
        if matches!(option, LiveOption::OutputDriver { .. }) && state.audio_output.is_some() {
            commands.extend(paused_frame_refresh(state));
        }
    }
    Ok(commands)
}

pub(super) fn device_commands(device: Vec<String>, state: &Playback) -> Vec<Vec<String>> {
    let reopen_output = match state.audio_output.as_deref() {
        Some("wasapi") => cfg!(target_os = "windows"),
        Some("coreaudio" | "avfoundation") => cfg!(target_os = "macos"),
        _ => false,
    };
    let refresh_frame = reopen_output && state.audio_device.as_ref() != device.get(2);
    let mut commands = vec![device];
    if refresh_frame {
        commands.extend(paused_frame_refresh(state));
    }
    commands
}

fn paused_frame_refresh(state: &Playback) -> Option<Vec<String>> {
    if state.phase != Phase::Paused || !state.seekable {
        return None;
    }
    // Audio output can close during a route change while the paused decoder
    // has no new frame to feed its replacement.
    let position = state.position.filter(|position| position.is_finite())?;
    Some(vec![
        "no-osd".into(),
        "seek".into(),
        position.to_string(),
        "absolute+exact".into(),
    ])
}

fn preferred_device(name: &str, state: &Playback) -> Result<Vec<String>, CommandError> {
    if name.is_empty() || name.contains('\0') {
        return Command::AudioDevice(name.into()).audio_args();
    }
    let listed = |id: &str| state.audio_devices.iter().any(|device| device.name == id);
    let resolved = state
        .audio_output
        .as_deref()
        .and_then(|driver| device_alias(name, driver))
        .filter(|alias| listed(alias))
        .or_else(|| listed(name).then(|| name.to_owned()))
        .unwrap_or_else(|| "auto".into());
    Command::AudioDevice(resolved).audio_args()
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
