//! Keep plugin tab labels and identifiers aligned while projecting them to Slint.
use crate::PlayerWindow;
use riina_ui::PlayerSidebarState;
use slint::{Model, SharedString};

type Tab = (SharedString, SharedString);

pub(super) fn add(app: &PlayerWindow, identifier: &str, label: &str) {
    let sidebar = app.sidebar_state();
    let mut tabs = current_tabs(&sidebar);
    if let Some((_, current_label)) = tabs.iter_mut().find(|(key, _)| key.as_str() == identifier) {
        *current_label = label.into();
    } else {
        tabs.push((identifier.into(), label.into()));
    }
    project_tabs(&sidebar, tabs);
}

pub(super) fn remove(app: &PlayerWindow, identifier: &str) {
    let sidebar = app.sidebar_state();
    let mut tabs = current_tabs(&sidebar);
    tabs.retain(|(key, _)| key.as_str() != identifier);
    if sidebar.get_plugin_sidebar_selected_identifier().as_str() == identifier {
        sidebar.set_plugin_sidebar_selected_identifier(SharedString::default());
    }
    project_tabs(&sidebar, tabs);
}

pub(super) fn select(app: &PlayerWindow, identifier: &str) {
    let sidebar = app.sidebar_state();
    sidebar.set_plugin_sidebar_selected_identifier(identifier.into());
    if sidebar.get_leading_sidebar() != 7 && sidebar.get_sidebar() != 7 {
        // Preserve the side of an already-open panel when selecting another tab.
        crate::sidebar_preferences::show_plugins_panel(app);
    }
    update_selected_index(&sidebar);
}

fn current_tabs(sidebar: &PlayerSidebarState<'_>) -> Vec<Tab> {
    sidebar
        .get_plugin_sidebar_identifiers()
        .iter()
        .zip(sidebar.get_plugin_sidebar_labels().iter())
        .collect()
}

fn project_tabs(sidebar: &PlayerSidebarState<'_>, tabs: Vec<Tab>) {
    let (keys, labels): (Vec<_>, Vec<_>) = tabs.into_iter().unzip();
    sidebar.set_plugin_sidebar_identifiers(riina_ui::row_model(keys));
    sidebar.set_plugin_sidebar_labels(riina_ui::row_model(labels));
    update_selected_index(sidebar);
}

fn update_selected_index(sidebar: &PlayerSidebarState<'_>) {
    let selected = sidebar.get_plugin_sidebar_selected_identifier();
    let index = sidebar
        .get_plugin_sidebar_identifiers()
        .iter()
        .position(|key| key == selected)
        .map_or(-1, |index| index as i32);
    sidebar.set_plugin_sidebar_selected_index(index);
}
