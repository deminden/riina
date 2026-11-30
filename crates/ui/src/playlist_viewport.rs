//! Keep only the visible playlist rows and their input owners in the item tree.
use crate::{
    CatalogRow, PlayerCatalogState, PlayerWindow, PlaylistRowSlot, PlaylistViewport,
    PlaylistViewportRequest,
};
use slint_runtime::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::{ops::Range, rc::Rc};

pub fn bind_playlist_viewports(player: &PlayerWindow) {
    let catalog = player.global::<PlayerCatalogState>();
    let leading = Rc::new(VecModel::default());
    let trailing = Rc::new(VecModel::default());
    let music = Rc::new(VecModel::default());
    catalog.set_leading_playlist_slots(ModelRc::from(leading.clone()));
    catalog.set_trailing_playlist_slots(ModelRc::from(trailing.clone()));
    catalog.set_music_playlist_slots(ModelRc::from(music.clone()));
    let weak = player.as_weak();
    catalog.on_update_playlist_viewport(move |viewport, request| {
        let Some(player) = weak.upgrade() else {
            return -1;
        };
        let source = player.global::<PlayerCatalogState>().get_playlist();
        let slots = match viewport {
            PlaylistViewport::Leading => &leading,
            PlaylistViewport::Trailing => &trailing,
            PlaylistViewport::Music => &music,
        };
        update_slots(slots, &source, &request)
    });
}

fn update_slots(
    slots: &VecModel<PlaylistRowSlot>,
    source: &ModelRc<CatalogRow>,
    request: &PlaylistViewportRequest,
) -> i32 {
    let visible = visible_indices(request, source.row_count());
    let mut indices: Vec<_> = visible.collect();
    if let Some(index) = index_in_model(request.navigation, source.row_count()) {
        indices.push(index);
    }
    for token in [
        &request.focused,
        &request.dragged,
        &request.edit_focus,
        &request.rebuild_focus,
    ] {
        if let Some(index) = pinned_index(slots, source, token) {
            indices.push(index);
        }
    }
    indices.sort_unstable();
    indices.dedup();

    let desired: Vec<_> = indices
        .into_iter()
        .filter_map(|index| {
            let token = source.row_data(index)?.token;
            let index = i32::try_from(index).ok()?;
            Some(PlaylistRowSlot {
                index,
                focus_requested: index == request.navigation
                    || (!token.is_empty()
                        && (token == request.edit_focus || token == request.rebuild_focus)),
                token,
            })
        })
        .collect();
    reconcile_slots(slots, &desired);
    desired
        .iter()
        .find(|slot| slot.focus_requested)
        .map_or(-1, |slot| slot.index)
}

fn visible_indices(request: &PlaylistViewportRequest, count: usize) -> Range<usize> {
    let first = usize::try_from(request.first).unwrap_or(0).min(count);
    let end = usize::try_from(request.end).unwrap_or(0).min(count);
    first..end
}

fn index_in_model(index: i32, count: usize) -> Option<usize> {
    usize::try_from(index).ok().filter(|index| *index < count)
}

fn pinned_index(
    slots: &VecModel<PlaylistRowSlot>,
    source: &ModelRc<CatalogRow>,
    token: &SharedString,
) -> Option<usize> {
    if token.is_empty() {
        return None;
    }
    // While scrolling, a pinned row's previous index is normally still valid.
    let known = slots
        .iter()
        .find(|slot| slot.token == *token)
        .and_then(|slot| index_in_model(slot.index, source.row_count()))
        .filter(|index| {
            source
                .row_data(*index)
                .is_some_and(|row| row.token == *token)
        });
    known.or_else(|| source.iter().position(|row| row.token == *token))
}

fn same_entry(left: &PlaylistRowSlot, right: &PlaylistRowSlot) -> bool {
    left.token == right.token && (!left.token.is_empty() || left.index == right.index)
}

fn reconcile_slots(slots: &VecModel<PlaylistRowSlot>, desired: &[PlaylistRowSlot]) {
    // Preserve the repeater instances in the overlap, especially the row that
    // owns a pointer grab as the scroll position passes it.
    for (index, slot) in slots
        .iter()
        .enumerate()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        if !desired.iter().any(|entry| same_entry(&slot, entry)) {
            slots.remove(index);
        }
    }
    for (index, entry) in desired.iter().enumerate() {
        if let Some(current) = slots.row_data(index).filter(|slot| same_entry(slot, entry)) {
            if current != *entry {
                slots.set_row_data(index, entry.clone());
            }
        } else {
            if let Some(previous) = slots
                .iter()
                .enumerate()
                .skip(index + 1)
                .find_map(|(offset, slot)| same_entry(&slot, entry).then_some(offset))
            {
                slots.remove(previous);
            }
            slots.insert(index, entry.clone());
        }
    }
}
