//! Connect the focused playlist row to the platform's input method.
use crate::PlayerWindow;
#[cfg(target_os = "linux")]
use crate::platform;
use riina_ui::{
    PlayerCatalogState, PlayerControlActions, PlayerDialogState, PlayerSidebarState,
    PlaylistInteraction, PlaylistPluginPopupState,
};
use slint::{
    ComponentHandle, Model,
    winit_030::{
        WinitWindowAccessor,
        winit::{
            dpi::{LogicalPosition, LogicalSize},
            window::ImePurpose,
        },
    },
};
use std::cell::Cell;
#[cfg(target_os = "linux")]
use std::rc::Rc;

pub(super) fn install(app: &PlayerWindow) {
    let weak = app.as_weak();
    let active = Cell::new(false);
    #[cfg(target_os = "linux")]
    let commit: Rc<platform::PlaylistImeCommit> = {
        let player = weak.clone();
        Rc::new(move |text| {
            if let Some(app) = player.upgrade() {
                commit_type_selection(&app, text);
            }
        })
    };
    app.global::<PlaylistInteraction>()
        .on_type_select_input_method(move |target| {
            if let Some(app) = weak.upgrade() {
                app.window().with_winit_window(|window| {
                    #[cfg(target_os = "linux")]
                    if platform::set_playlist_ime(window, &target, &commit) {
                        return;
                    }
                    if active.replace(target.active) != target.active {
                        if target.active {
                            window.set_ime_purpose(ImePurpose::Normal);
                        }
                        // Windows needs the input context attached before it can
                        // accept the candidate position. A move keeps that context.
                        window.set_ime_allowed(target.active);
                    }
                    if target.active {
                        window.set_ime_cursor_area(
                            LogicalPosition::new(target.x, target.y),
                            LogicalSize::new(1.0, target.height),
                        );
                    }
                });
            }
        });
}

pub(in super::super::super) fn refresh_type_selection_ime(app: &PlayerWindow) {
    let interaction = app.global::<PlaylistInteraction>();
    let target = interaction.get_ime_target();
    if target.active {
        interaction.invoke_type_select_input_method(target);
    }
}

pub(in super::super::super) fn commit_type_selection(app: &PlayerWindow, text: &str) -> bool {
    let interaction = app.global::<PlaylistInteraction>();
    let sidebar = app.global::<PlayerSidebarState>();
    let focused = interaction.get_focused_playlist_token();
    if focused.is_empty()
        || !interaction.get_ime_target().active
        || sidebar.get_visible_catalog_pane() != 4
        || sidebar.get_playlist_viewport() != interaction.get_focused_playlist_viewport()
        || interaction.get_playlist_drag_active()
        || app.global::<PlayerDialogState>().get_dialog_open()
        || app.global::<PlaylistPluginPopupState>().get_shown()
        || app.global::<PlayerControlActions>().get_mpv_console_ready()
    {
        return false;
    }
    let rows = app.global::<PlayerCatalogState>().get_playlist();
    let Some(index) = rows
        .iter()
        .position(|row| row.token == focused)
        .and_then(|index| i32::try_from(index).ok())
    else {
        return false;
    };
    let matched = interaction.invoke_type_select(index, text.into());
    if matched < 0 {
        return false;
    }
    if matched != index
        && let Some(row) = rows.row_data(matched as usize)
    {
        // Mount the matched row even when it lies outside the visible viewport.
        interaction.set_rebuild_focus_target(row.token);
    }
    true
}
