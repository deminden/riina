//! Say what a plugin operation is doing in the language of the Settings window.
use crate::PreferencesWindow;
use riina_ui::{PluginStatus, PluginStatusText};
use slint::{ComponentHandle, SharedString};

pub(super) fn describe(
    window: &PreferencesWindow,
    status: PluginStatus,
    argument: impl ToString,
) -> SharedString {
    window
        .global::<PluginStatusText>()
        .invoke_describe(status, argument.to_string().into())
}

pub(super) fn show(window: &PreferencesWindow, status: PluginStatus, argument: impl ToString) {
    window.set_plugin_update_status(describe(window, status, argument));
}
