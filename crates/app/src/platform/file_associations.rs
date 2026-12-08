//! The platform owns registration, native settings and worker lifetime for media associations.
use crate::PreferencesWindow;
use riina_ui::UtilitySettingsState;
use slint::{ComponentHandle, SharedString};

/// The media groups a default-app registration covers.
#[derive(Clone, Copy)]
pub(crate) struct MediaGroups {
    pub(crate) video: bool,
    pub(crate) audio: bool,
    pub(crate) playlists: bool,
}

#[cfg(target_os = "linux")]
pub(crate) fn set_for_media(window: &PreferencesWindow, groups: MediaGroups) {
    let weak = window.as_weak();
    let settings = window.global::<UtilitySettingsState>();
    settings.set_utilities_status(settings.get_default_app_updating());
    let worker = crate::background::spawn_named("riina-file-associations", move || {
        let result = register(groups);
        // A detached utility window no longer has a status line to update.
        // The result has no recipient once its window or event loop closes.
        let _ = crate::background::to_ui(weak, move |window| apply_result(&window, result));
    });
    if let Err(error) = worker {
        settings.set_utilities_status(
            settings.invoke_default_app_worker_failed(error.to_string().into()),
        );
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn set_for_media(window: &PreferencesWindow, groups: MediaGroups) {
    apply_result(window, register(groups));
}

fn apply_result(window: &PreferencesWindow, result: std::io::Result<usize>) {
    let settings = window.global::<UtilitySettingsState>();
    let status = match result {
        Ok(count) => default_app_status(&settings, i32::try_from(count).unwrap_or(i32::MAX)),
        Err(error) => settings.invoke_default_app_registration_failed(error.to_string().into()),
    };
    settings.set_utilities_status(status);
}

/// Registers the checked media groups with the current platform's default-app service.
fn register(groups: MediaGroups) -> std::io::Result<usize> {
    #[cfg(target_os = "windows")]
    {
        super::windows::services::register_default_file_types(groups)
    }
    #[cfg(not(target_os = "windows"))]
    {
        super::unix::services::register_default_file_types(groups)
    }
}

fn default_app_status(settings: &UtilitySettingsState<'_>, count: i32) -> SharedString {
    #[cfg(target_os = "windows")]
    {
        match std::process::Command::new("explorer.exe")
            .arg("ms-settings:defaultapps")
            .spawn()
        {
            Ok(_) => settings.invoke_default_app_windows_ready(count),
            Err(error) => {
                settings.invoke_default_app_windows_settings_failed(count, error.to_string().into())
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        settings.invoke_default_app_macos_ready(count)
    }
    #[cfg(target_os = "linux")]
    {
        settings.invoke_default_app_linux_ready(count)
    }
}
