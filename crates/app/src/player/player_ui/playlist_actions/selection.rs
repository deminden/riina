//! Keep the playlist range anchor on a native entry across model changes.
use super::super::catalog::install_playlist_selection;
use crate::{CatalogRow, PlayerWindow};
use riina_ui::{PlayerCatalogState, PlayerSidebarActions, PlaylistInteraction};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, collections::HashSet, rc::Rc};

#[derive(Default)]
pub(super) struct Selection {
    anchor: RefCell<Option<SharedString>>,
}

impl Selection {
    pub(super) fn install(app: &PlayerWindow) -> Rc<Self> {
        let selection = Rc::new(Self::default());
        let actions = app.global::<PlayerSidebarActions>();
        let weak = app.as_weak();
        let clear = selection.clone();
        actions.on_clear_playlist_selection(move || {
            *clear.anchor.borrow_mut() = None;
            if let Some(app) = weak.upgrade() {
                install_playlist_selection(&app, &[]);
            }
        });

        let weak = app.as_weak();
        let select = selection.clone();
        actions.on_select_playlist_row(move |index, extend, range| {
            weak.upgrade().map_or_else(ModelRc::default, |app| {
                select.select(&app, index, extend, range)
            })
        });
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
        *self.anchor.borrow_mut() = Some(focused);
        let tokens = rows.iter().map(|row| row.token).collect::<Vec<_>>();
        install_playlist_selection(app, &tokens);
        app.global::<PlaylistInteraction>()
            .set_selected_playlist_tokens(ModelRc::new(VecModel::from(tokens)));
    }
}

#[cfg(test)]
mod tests;
