//! Translate editable Audio controls into validated, portable mpv preferences.
mod devices;

use super::model::{PreferenceSection, SectionError};
use crate::{AudioSettingsState, PreferencesWindow};
#[cfg(any(target_os = "macos", test))]
pub(crate) use devices::refresh_devices;
pub(crate) use devices::{install_devices, observe_devices};
use devices::{select_device, selected_device, synchronize_driver};
use riina_core::audio_preferences::{
    Driver, Gapless, LiveOption, OutputDevice, ReplayGain, Settings, SpdifCodec,
};
use slint::ComponentHandle;

const REPLAY_GAIN_MODES: [ReplayGain; 3] = [ReplayGain::Off, ReplayGain::Track, ReplayGain::Album];
const GAPLESS_MODES: [Gapless; 3] = [Gapless::Disabled, Gapless::Weak, Gapless::Strong];

impl PreferenceSection for Settings {
    fn get(all: &riina_core::Preferences) -> Self {
        all.audio.clone()
    }

    fn put(self, all: &mut riina_core::Preferences) {
        all.audio = self;
    }

    fn read_window(window: &PreferencesWindow) -> Result<Self, SectionError> {
        current_window(window).map_err(SectionError::from)
    }

    fn write_window(&self, window: &PreferencesWindow) {
        install_driver(window, self);
        devices::restore_selection(window, &self.preferred_device());
        install_output_options(window, self);
    }

    fn needs_restart(&self, previous: &Self) -> bool {
        (self.driver != previous.driver && !self.driver.applies_live())
            || self.initial_volume_enabled != previous.initial_volume_enabled
            || self.initial_volume != previous.initial_volume
    }
}

fn number<T: std::str::FromStr>(text: &str, label: &str) -> Result<T, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("{label} must be a number"))
}

fn selected<T: Copy>(items: &[T], index: i32, label: &str) -> Result<T, String> {
    usize::try_from(index)
        .ok()
        .and_then(|index| items.get(index))
        .copied()
        .ok_or_else(|| format!("Invalid {label} selection"))
}

pub(crate) fn current_window(window: &crate::PreferencesWindow) -> Result<Settings, String> {
    let audio = window.global::<AudioSettingsState>();
    let drivers = Driver::choices_for_current_platform();
    let device = selected_device(window).ok_or("Invalid audio device selection")?;
    let driver = selected(drivers, audio.get_audio_driver_index(), "audio driver")?;
    let mut preferences = Settings {
        audio_threads: number(audio.get_audio_threads_text().as_str(), "Audio threads")?,
        driver,
        device: device.name,
        device_description: device.description,
        spdif: [
            (audio.get_audio_spdif_ac3(), SpdifCodec::Ac3),
            (audio.get_audio_spdif_dts(), SpdifCodec::Dts),
            (audio.get_audio_spdif_dts_hd(), SpdifCodec::DtsHd),
            (audio.get_audio_spdif_eac3(), SpdifCodec::Eac3),
            (audio.get_audio_spdif_truehd(), SpdifCodec::TrueHd),
        ]
        .into_iter()
        .filter_map(|(enabled, codec)| enabled.then_some(codec))
        .collect(),
        initial_volume_enabled: audio.get_audio_initial_volume_enabled(),
        initial_volume: number(
            audio.get_audio_initial_volume_text().as_str(),
            "Initial volume",
        )?,
        replay_gain: selected(
            &REPLAY_GAIN_MODES,
            audio.get_audio_replay_gain_index(),
            "ReplayGain",
        )?,
        replay_gain_preamp: number(
            audio.get_audio_replay_gain_preamp_text().as_str(),
            "ReplayGain preamp",
        )?,
        replay_gain_clip: audio.get_audio_replay_gain_clip(),
        replay_gain_fallback: number(
            audio.get_audio_replay_gain_fallback_text().as_str(),
            "ReplayGain fallback",
        )?,
        gapless: selected(
            &GAPLESS_MODES,
            audio.get_audio_gapless_index(),
            "gapless playback",
        )?,
        preferred_languages: audio.get_audio_preferred_languages().to_string(),
    };
    preferences.validate().map_err(|error| error.to_string())?;
    synchronize_driver(window, &mut preferences);
    Ok(preferences)
}

pub(crate) fn install_window(
    window: &crate::PreferencesWindow,
    preferences: &Settings,
    available_devices: &[OutputDevice],
) {
    install_driver(window, preferences);
    install_devices(window, &preferences.preferred_device(), available_devices);
    install_output_options(window, preferences);
}

fn install_driver(window: &PreferencesWindow, preferences: &Settings) {
    let audio = window.global::<AudioSettingsState>();
    let drivers = Driver::choices_for_current_platform();
    let default_caption = window
        .global::<riina_ui::MediaSettingsText>()
        .get_system_default();
    audio.set_audio_driver_options(slint::ModelRc::new(slint::VecModel::from(
        drivers
            .iter()
            .map(|driver| match driver {
                Driver::Default => default_caption.clone(),
                driver => driver.label().into(),
            })
            .collect::<Vec<slint::SharedString>>(),
    )));
    select_driver(window, preferences.driver);
}

fn select_driver(window: &PreferencesWindow, driver: Driver) {
    let index = Driver::choices_for_current_platform()
        .iter()
        .position(|candidate| *candidate == driver)
        .unwrap_or(0);
    window
        .global::<AudioSettingsState>()
        .set_audio_driver_index(index as i32);
}

fn install_output_options(window: &PreferencesWindow, preferences: &Settings) {
    let audio = window.global::<AudioSettingsState>();
    let text = window.global::<riina_ui::MediaSettingsText>();
    audio.set_audio_initial_volume_enabled(preferences.initial_volume_enabled);
    audio.set_audio_initial_volume_text(preferences.initial_volume.to_string().into());
    audio.set_audio_replay_gain_options(text.get_replay_gain_options());
    audio.set_audio_gapless_options(text.get_gapless_options());
    for option in preferences.live_options() {
        install_live_option(window, &option);
    }
}

pub(crate) fn install_live_option(window: &PreferencesWindow, option: &LiveOption) {
    let audio = window.global::<AudioSettingsState>();
    match option {
        LiveOption::DecoderThreads(threads) => {
            audio.set_audio_threads_text(threads.to_string().into());
        }
        LiveOption::PreferredLanguages(languages) => {
            audio.set_audio_preferred_languages(languages.as_str().into());
            crate::language_token_preferences::install_audio(window, languages);
        }
        LiveOption::Passthrough(codecs) => {
            audio.set_audio_spdif_ac3(codecs.contains(&SpdifCodec::Ac3));
            audio.set_audio_spdif_dts(codecs.contains(&SpdifCodec::Dts));
            audio.set_audio_spdif_dts_hd(codecs.contains(&SpdifCodec::DtsHd));
            audio.set_audio_spdif_eac3(codecs.contains(&SpdifCodec::Eac3));
            audio.set_audio_spdif_truehd(codecs.contains(&SpdifCodec::TrueHd));
        }
        LiveOption::ReplayGain(options) => {
            audio.set_audio_replay_gain_index(
                REPLAY_GAIN_MODES
                    .iter()
                    .position(|mode| *mode == options.mode)
                    .unwrap_or(0) as i32,
            );
            audio.set_audio_replay_gain_preamp_text(options.preamp.to_string().into());
            audio.set_audio_replay_gain_clip(options.clip);
            audio.set_audio_replay_gain_fallback_text(options.fallback.to_string().into());
        }
        LiveOption::Gapless(mode) => {
            audio.set_audio_gapless_index(
                GAPLESS_MODES
                    .iter()
                    .position(|value| value == mode)
                    .unwrap_or(1) as i32,
            );
        }
        LiveOption::PreferredDevice(device) => select_device(window, &device.name),
        LiveOption::OutputDriver {
            driver,
            preferred_device,
        } => {
            select_driver(window, *driver);
            devices::restore_selection(window, preferred_device);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::Model;

    #[test]
    fn output_device_ids_stay_bound_to_their_selected_driver() {
        assert!(Driver::Wasapi.accepts_device("auto"));
        assert!(Driver::Wasapi.accepts_device("wasapi/{endpoint}"));
        assert!(!Driver::Wasapi.accepts_device("dsound/{endpoint}"));
        assert!(!Driver::Wasapi.accepts_device("openal"));
        assert!(Driver::Default.accepts_device("coreaudio/{endpoint}"));
    }

    #[test]
    fn device_choices_follow_the_driver_and_keep_a_saved_incompatible_endpoint_visible() {
        i_slint_backend_testing::init_no_event_loop();
        let window = PreferencesWindow::new().unwrap();
        let form = window.global::<AudioSettingsState>();
        let driver = Driver::choices_for_current_platform()[1];
        let own = OutputDevice {
            name: format!("{}/output", driver.native_value()),
            description: "Compatible endpoint".into(),
        };
        let other = OutputDevice {
            name: "openal".into(),
            description: "Other driver endpoint".into(),
        };
        let preferences = Settings {
            driver,
            device: other.name.clone(),
            device_description: other.description.clone(),
            ..Settings::default()
        };
        install_window(&window, &preferences, &[other.clone(), own.clone()]);
        let names = || form.get_audio_device_names().iter().collect::<Vec<_>>();
        assert_eq!(names(), ["auto", &own.name, "openal"]);
        assert_eq!(form.get_audio_device_index(), 2);
        assert_eq!(current_window(&window).unwrap().preferred_device(), other);
        assert!(
            form.get_audio_device_options()
                .row_data(2)
                .unwrap()
                .contains("missing")
        );

        form.set_audio_driver_index(0);
        assert_eq!(current_window(&window).unwrap().preferred_device(), other);
        assert_eq!(names(), ["auto", "openal", &own.name]);
        assert_eq!(form.get_audio_device_index(), 1);
        assert!(
            !form
                .get_audio_device_options()
                .row_data(1)
                .unwrap()
                .contains("missing")
        );
    }

    #[test]
    fn localized_device_caption_keeps_the_saved_device_description()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let window = PreferencesWindow::new()?;
        let audio = window.global::<AudioSettingsState>();
        let preferences = Settings {
            driver: Driver::Default,
            device: "fixture/missing-device".into(),
            device_description: "Fixture speakers".into(),
            replay_gain: ReplayGain::Album,
            gapless: Gapless::Strong,
            ..Default::default()
        };

        for (locale, missing, default_driver) in [
            ("en", "missing", "System Default"),
            ("ru", "недоступно", "Системное по умолчанию"),
            ("ar", "غير متاح", "إعداد النظام الافتراضي"),
        ] {
            slint::select_bundled_translation(locale)?;
            install_window(&window, &preferences, &[]);
            assert_eq!(
                audio
                    .get_audio_driver_options()
                    .row_data(0)
                    .ok_or("Missing driver")?,
                default_driver
            );
            assert_eq!(
                audio
                    .get_audio_device_options()
                    .row_data(1)
                    .ok_or("Missing device option")?,
                format!("[Fixture speakers ({missing})] fixture/missing-device").as_str()
            );
            let current = current_window(&window)?;
            assert_eq!(current.device, preferences.device);
            assert_eq!(current.device_description, preferences.device_description);
            assert_eq!(current.replay_gain, ReplayGain::Album);
            assert_eq!(current.gapless, Gapless::Strong);
        }
        slint::select_bundled_translation("en")?;
        Ok(())
    }
}
