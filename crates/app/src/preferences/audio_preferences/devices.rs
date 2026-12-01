//! Project the saved endpoint alongside the currently enumerated outputs.

use crate::{AudioSettingsState, PreferencesWindow};
use riina_core::audio_preferences::{Driver, OutputDevice, Settings, device_alias};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::{rc::Rc, sync::Arc, time::Duration};

pub(super) fn select_device(window: &PreferencesWindow, name: &str) {
    let audio = window.global::<AudioSettingsState>();
    let index = audio
        .get_audio_device_names()
        .iter()
        .position(|device| device.as_str() == name)
        .unwrap_or(0);
    audio.set_audio_device_index(index as i32);
}

pub(super) fn selected_device(window: &PreferencesWindow) -> Option<OutputDevice> {
    let audio = window.global::<AudioSettingsState>();
    let index = usize::try_from(audio.get_audio_device_index()).ok()?;
    Some(OutputDevice {
        name: audio.get_audio_device_names().row_data(index)?.to_string(),
        description: audio
            .get_audio_device_descriptions()
            .row_data(index)?
            .to_string(),
    })
}

pub(crate) fn install_devices(
    window: &crate::PreferencesWindow,
    preferred: &OutputDevice,
    available_devices: &[OutputDevice],
) {
    let audio = window.global::<AudioSettingsState>();
    audio.set_available_audio_device_names(strings(
        available_devices.iter().map(|device| &device.name),
    ));
    audio.set_available_audio_device_descriptions(strings(
        available_devices.iter().map(|device| &device.description),
    ));
    project_choices(window, preferred, available_devices);
}

fn strings<'a>(values: impl Iterator<Item = &'a String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        values
            .map(|value| value.as_str().into())
            .collect::<Vec<_>>(),
    ))
}

fn available_devices(window: &PreferencesWindow) -> Vec<OutputDevice> {
    let audio = window.global::<AudioSettingsState>();
    audio
        .get_available_audio_device_names()
        .iter()
        .zip(audio.get_available_audio_device_descriptions().iter())
        .map(|(name, description)| OutputDevice {
            name: name.to_string(),
            description: description.to_string(),
        })
        .collect()
}

pub(super) fn restore_selection(window: &PreferencesWindow, preferred: &OutputDevice) {
    project_choices(window, preferred, &available_devices(window));
}

pub(super) fn synchronize_driver(window: &PreferencesWindow, settings: &mut Settings) {
    let audio = window.global::<AudioSettingsState>();
    if audio.get_audio_device_list_driver_index() == audio.get_audio_driver_index() {
        return;
    }
    let available = available_devices(window);
    if let Some(alias) = device_alias(&settings.device, settings.driver.native_value())
        && let Some(device) = available.iter().find(|device| device.name == alias)
    {
        settings.device.clone_from(&device.name);
        settings.device_description.clone_from(&device.description);
    }
    project_choices(window, &settings.preferred_device(), &available);
}

fn project_choices(
    window: &PreferencesWindow,
    preferred: &OutputDevice,
    available_devices: &[OutputDevice],
) {
    let audio = window.global::<AudioSettingsState>();
    let index = audio.get_audio_driver_index();
    let driver = usize::try_from(index)
        .ok()
        .and_then(|index| Driver::choices_for_current_platform().get(index))
        .copied()
        .unwrap_or_else(Driver::platform_default);
    audio.set_audio_device_list_driver_index(index);
    let text = window.global::<riina_ui::MediaSettingsText>();
    let mut devices = vec![("auto".to_owned(), "Autoselect device".to_owned())];
    devices.extend(
        available_devices
            .iter()
            .filter(|device| device.name != "auto" && driver.accepts_device(&device.name))
            .map(|device| (device.name.clone(), device.description.clone())),
    );
    let missing = !devices.iter().any(|(name, _)| name == &preferred.name);
    if missing {
        devices.push((preferred.name.clone(), preferred.description.clone()));
    }
    let selected_device = devices
        .iter()
        .position(|(name, _)| name == &preferred.name)
        .unwrap_or(0);
    let automatic_caption = text.get_automatic_device();
    audio.set_audio_device_names(slint::ModelRc::new(slint::VecModel::from(
        devices
            .iter()
            .map(|(name, _)| name.clone().into())
            .collect::<Vec<slint::SharedString>>(),
    )));
    audio.set_audio_device_descriptions(slint::ModelRc::new(slint::VecModel::from(
        devices
            .iter()
            .map(|(_, description)| description.clone().into())
            .collect::<Vec<slint::SharedString>>(),
    )));
    audio.set_audio_device_options(slint::ModelRc::new(slint::VecModel::from(
        devices
            .into_iter()
            .map(|(name, description)| {
                let caption = if name == "auto" {
                    automatic_caption.clone()
                } else if missing && name == preferred.name {
                    text.invoke_missing_device(description.into())
                } else {
                    description.into()
                };
                text.invoke_device_caption(caption, name.into())
            })
            .collect::<Vec<slint::SharedString>>(),
    )));
    audio.set_audio_device_index(selected_device as i32);
}

pub(crate) fn observe_devices(
    window: &PreferencesWindow,
    timer: &Rc<slint::Timer>,
    mut previous: Arc<Vec<OutputDevice>>,
    read: impl Fn() -> Arc<Vec<OutputDevice>> + 'static,
) {
    crate::windows::visible_refresh::run(
        window,
        timer,
        Duration::from_millis(750),
        move |window| {
            let available = read();
            if previous != available {
                refresh_devices(window, &available);
                previous = available;
            }
        },
    );
}

pub(crate) fn refresh_devices(window: &PreferencesWindow, available_devices: &[OutputDevice]) {
    if let Some(preferred) = selected_device(window) {
        install_devices(window, &preferred, available_devices);
    }
}
