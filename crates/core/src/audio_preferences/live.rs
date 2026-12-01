use super::{Driver, Gapless, OutputDevice, ReplayGainOptions, Settings, SpdifCodec};
use crate::PreferenceError;

#[derive(Debug, Clone, PartialEq)]
pub enum LiveOption {
    DecoderThreads(u8),
    PreferredLanguages(String),
    Passthrough(Vec<SpdifCodec>),
    ReplayGain(ReplayGainOptions),
    Gapless(Gapless),
    PreferredDevice(OutputDevice),
    OutputDriver {
        driver: Driver,
        preferred_device: OutputDevice,
    },
}

impl Settings {
    pub fn preferred_device(&self) -> OutputDevice {
        OutputDevice {
            name: self.device.clone(),
            description: self.device_description.clone(),
        }
    }

    pub fn output_edit(&self, previous: &Self) -> Option<LiveOption> {
        if self.driver != previous.driver {
            return self
                .driver
                .applies_live()
                .then(|| LiveOption::OutputDriver {
                    driver: self.driver,
                    preferred_device: self.preferred_device(),
                });
        }
        (self.device != previous.device)
            .then(|| LiveOption::PreferredDevice(self.preferred_device()))
    }

    pub fn live_changes(&self, previous: &Self) -> Vec<LiveOption> {
        self.live_options()
            .into_iter()
            .zip(previous.live_options())
            .filter_map(|(selected, previous)| (selected != previous).then_some(selected))
            .collect()
    }

    pub fn live_options(&self) -> [LiveOption; 5] {
        [
            LiveOption::DecoderThreads(self.audio_threads),
            LiveOption::PreferredLanguages(self.preferred_languages.clone()),
            LiveOption::Passthrough(ordered_codecs(&self.spdif).collect()),
            LiveOption::ReplayGain(self.replay_gain_options()),
            LiveOption::Gapless(self.gapless),
        ]
    }
}

impl LiveOption {
    pub fn same_setting(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }

    pub fn apply_to(&self, target: &mut Settings) {
        match self {
            Self::DecoderThreads(threads) => target.audio_threads = *threads,
            Self::PreferredLanguages(languages) => target.preferred_languages.clone_from(languages),
            Self::Passthrough(codecs) => target.spdif.clone_from(codecs),
            Self::ReplayGain(gain) => target.set_replay_gain_options(*gain),
            Self::Gapless(mode) => target.gapless = *mode,
            Self::OutputDriver {
                driver,
                preferred_device: device,
            } => {
                target.driver = *driver;
                target.device.clone_from(&device.name);
                target.device_description.clone_from(&device.description);
            }
            Self::PreferredDevice(device) => {
                target.device.clone_from(&device.name);
                target.device_description.clone_from(&device.description);
            }
        }
    }

    pub(crate) fn engine_values(&self) -> Result<Vec<(&'static str, String)>, PreferenceError> {
        let setting = match self {
            Self::DecoderThreads(threads) => {
                validate_threads(*threads)?;
                ("ad-lavc-threads", threads.to_string())
            }
            Self::PreferredLanguages(languages) => {
                if languages.contains('\0') {
                    return Err(invalid_text());
                }
                ("alang", languages.clone())
            }
            Self::Passthrough(codecs) => (
                "audio-spdif",
                ordered_codecs(codecs)
                    .map(SpdifCodec::native_value)
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            Self::ReplayGain(options) => {
                options.validate()?;
                return Ok(options.engine_values().into());
            }
            Self::Gapless(mode) => ("gapless-audio", mode.native_value().into()),
            Self::PreferredDevice(device) => ("audio-device", device.name.clone()),
            Self::OutputDriver { driver, .. } => (
                "ao",
                if *driver == Driver::Default {
                    // Clearing the driver's list restores mpv's automatic selection.
                    String::new()
                } else {
                    driver.native_value().into()
                },
            ),
        };
        Ok(vec![setting])
    }
}

fn ordered_codecs(codecs: &[SpdifCodec]) -> impl Iterator<Item = SpdifCodec> {
    SpdifCodec::ALL
        .into_iter()
        .filter(|codec| codecs.contains(codec))
}

pub(super) fn validate_threads(threads: u8) -> Result<(), PreferenceError> {
    if threads > 16 {
        return Err(PreferenceError::new(
            "audio",
            "Audio threads must be between 0 and 16",
        ));
    }
    Ok(())
}

pub(super) fn invalid_text() -> PreferenceError {
    PreferenceError::new("audio", "Audio preferences cannot contain a NUL character")
}
