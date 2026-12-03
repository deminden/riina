//! Keep the playlist range anchor on a native entry across model changes.
mod type_selection;

use super::super::catalog::install_playlist_selection;
use crate::{CatalogRow, PlayerWindow};
use riina_ui::{
    PlayerCatalogState, PlayerControlActions, PlayerDialogState, PlayerSidebarActions,
    PlayerSidebarState, PlaylistInteraction, PlaylistPluginPopupState,
};
use slint::{
    ComponentHandle, Model, ModelRc, SharedString, VecModel,
    winit_030::{
        WinitWindowAccessor,
        winit::{
            dpi::{LogicalPosition, LogicalSize},
            window::ImePurpose,
        },
    },
};
use std::{cell::RefCell, collections::HashSet, rc::Rc, time::Instant};
use type_selection::{TypeSelection, TypeSelectionResult};

#[derive(Default)]
pub(super) struct Selection {
    anchor: RefCell<Option<SharedString>>,
    type_selection: RefCell<TypeSelection>,
}

impl Selection {
    pub(super) fn install(app: &PlayerWindow) -> Rc<Self> {
        let selection = Rc::new(Self::default());
        let actions = app.global::<PlayerSidebarActions>();
        let weak = app.as_weak();
        let clear = selection.clone();
        actions.on_clear_playlist_selection(move || {
            *clear.anchor.borrow_mut() = None;
            clear.type_selection.borrow_mut().reset(Instant::now());
            if let Some(app) = weak.upgrade() {
                install_playlist_selection(&app, &[]);
            }
        });

        let weak = app.as_weak();
        let select = selection.clone();
        actions.on_select_playlist_row(move |index, extend, range| {
            select.type_selection.borrow_mut().reset(Instant::now());
            weak.upgrade().map_or_else(ModelRc::default, |app| {
                select.select(&app, index, extend, range)
            })
        });
        install_type_selection(app, &selection);
        selection
    }

    fn select(
        &self,
        app: &PlayerWindow,
        index: i32,
        extend: bool,
        range: bool,
    ) -> ModelRc<SharedString> {
        let rows = app.global::<PlayerCatalogState>().get_playlist();
        let selection = app
            .global::<PlaylistInteraction>()
            .get_selected_playlist_tokens();
        let Some((index, clicked)) = usize::try_from(index)
            .ok()
            .and_then(|index| rows.row_data(index).map(|row| (index, row.token)))
        else {
            return selection;
        };
        let tokens = if range {
            self.range(&rows, index, clicked, &selection, extend)
        } else if extend {
            self.toggle(clicked, selection.iter().collect())
        } else {
            *self.anchor.borrow_mut() = Some(clicked.clone());
            vec![clicked]
        };
        install_playlist_selection(app, &tokens);
        ModelRc::new(VecModel::from(tokens))
    }

    fn range(
        &self,
        rows: &ModelRc<CatalogRow>,
        index: usize,
        clicked: SharedString,
        selection: &ModelRc<SharedString>,
        extend: bool,
    ) -> Vec<SharedString> {
        let anchor = self
            .anchor
            .borrow()
            .as_ref()
            .and_then(|token| rows.iter().position(|row| row.token == *token));
        let previous: HashSet<_> = if extend || anchor.is_none() {
            selection.iter().collect()
        } else {
            HashSet::new()
        };
        let anchor = anchor.unwrap_or_else(|| {
            let (offset, token) = rows
                .iter()
                .enumerate()
                .filter(|(_, row)| previous.contains(&row.token))
                .min_by_key(|(offset, _)| index.abs_diff(*offset))
                .map_or((index, clicked), |(offset, row)| (offset, row.token));
            *self.anchor.borrow_mut() = Some(token);
            offset
        });
        let mut tokens = if extend {
            selection.iter().collect()
        } else {
            Vec::new()
        };
        tokens.extend(
            (anchor.min(index)..=anchor.max(index)).filter_map(|offset| {
                let token = rows.row_data(offset)?.token;
                (!extend || !previous.contains(&token)).then_some(token)
            }),
        );
        tokens
    }

    fn toggle(&self, clicked: SharedString, mut tokens: Vec<SharedString>) -> Vec<SharedString> {
        if let Some(index) = tokens.iter().position(|token| *token == clicked) {
            tokens.remove(index);
            if self.anchor.borrow().as_ref() == Some(&clicked) {
                *self.anchor.borrow_mut() = None;
            }
        } else {
            tokens.push(clicked.clone());
            *self.anchor.borrow_mut() = Some(clicked);
        }
        tokens
    }

    pub(super) fn select_all(
        &self,
        app: &PlayerWindow,
        rows: &ModelRc<CatalogRow>,
        focused: SharedString,
    ) {
        self.type_selection.borrow_mut().reset(Instant::now());
        *self.anchor.borrow_mut() = Some(focused);
        let tokens = rows.iter().map(|row| row.token).collect::<Vec<_>>();
        install_playlist_selection(app, &tokens);
        app.global::<PlaylistInteraction>()
            .set_selected_playlist_tokens(ModelRc::new(VecModel::from(tokens)));
    }
}

fn install_type_selection(app: &PlayerWindow, selection: &Rc<Selection>) {
    let interaction = app.global::<PlaylistInteraction>();
    let weak = app.as_weak();
    let select = selection.clone();
    interaction.on_type_select(move |index, text| {
        let (Some(app), Ok(index)) = (weak.upgrade(), usize::try_from(index)) else {
            return -1;
        };
        let rows = app.global::<PlayerCatalogState>().get_playlist();
        let result =
            select
                .type_selection
                .borrow_mut()
                .find(&rows, index, text.as_str(), Instant::now());
        match result {
            TypeSelectionResult::Unhandled => -1,
            TypeSelectionResult::Unchanged => i32::try_from(index).unwrap_or(-1),
            TypeSelectionResult::Selected(row) => {
                let Ok(row) = i32::try_from(row) else {
                    return -1;
                };
                let tokens = select.select(&app, row, false, false);
                app.global::<PlaylistInteraction>()
                    .set_selected_playlist_tokens(tokens);
                row
            }
        }
    });
    let reset = selection.clone();
    interaction
        .on_reset_type_select(move || reset.type_selection.borrow_mut().reset(Instant::now()));
    let weak = app.as_weak();
    interaction.on_type_select_input_method(move |enabled, x, y, height| {
        if let Some(app) = weak.upgrade() {
            app.window().with_winit_window(|window| {
                if enabled {
                    window.set_ime_purpose(ImePurpose::Normal);
                    window.set_ime_cursor_area(
                        LogicalPosition::new(x, y),
                        LogicalSize::new(1.0, height),
                    );
                }
                window.set_ime_allowed(enabled);
            });
        }
    });
}

pub(in super::super) fn commit_type_selection(app: &PlayerWindow, text: &str) -> bool {
    let interaction = app.global::<PlaylistInteraction>();
    let focused = interaction.get_focused_playlist_token();
    if focused.is_empty()
        || interaction.get_playlist_drag_active()
        || app.global::<PlayerDialogState>().get_dialog_open()
        || app.global::<PlaylistPluginPopupState>().get_shown()
        || app.global::<PlayerControlActions>().get_mpv_console_ready()
        || app
            .global::<PlayerSidebarState>()
            .get_visible_catalog_pane()
            != 4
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

#[cfg(test)]
mod tests;
