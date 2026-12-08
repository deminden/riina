//! Route outline selection through stable history references.
use super::{PlaybackHistoryRow, PlaybackHistoryWindow, read_selected_paths, write_selected_paths};
use crate::selection_keys::SelectionKeys;
use riina_ui::PlaybackHistoryNavigation as Navigation;
use slint::{ComponentHandle, Model, ModelRc, SharedString};
use std::{cell::RefCell, collections::HashSet, rc::Rc};

pub(super) type Anchor = Rc<RefCell<Option<SharedString>>>;

pub(super) fn connect(window: &PlaybackHistoryWindow, anchor: &Anchor) {
    let weak = window.as_weak();
    let pointer_anchor = anchor.clone();
    window.on_select_entry(move |path, index, extend, range| {
        let (Some(window), Ok(index)) = (weak.upgrade(), usize::try_from(index)) else {
            return;
        };
        if !window.get_confirmation_visible()
            && window
                .get_rows()
                .row_data(index)
                .is_some_and(|row| !row.is_group && row.path == path)
        {
            select(
                &window,
                &pointer_anchor,
                path,
                index,
                SelectionKeys { add: extend, range },
            );
        }
    });

    let weak = window.as_weak();
    let navigation_anchor = anchor.clone();
    window.on_navigate(move |direction, range, page| {
        let Some(window) = weak.upgrade() else { return };
        if !window.get_confirmation_visible() {
            navigate(&window, &navigation_anchor, direction, range, page);
        }
    });

    let weak = window.as_weak();
    let key_anchor = anchor.clone();
    window.on_select_all(move || {
        let Some(window) = weak.upgrade() else { return };
        if window.get_confirmation_visible() {
            return;
        }
        let rows = window.get_rows();
        let first = rows.iter().find(|row| !row.is_group).map(|row| row.path);
        window.set_focused_group(SharedString::default());
        window.set_selected_path(first.clone().unwrap_or_default());
        *key_anchor.borrow_mut() = first;
        let selected = rows
            .iter()
            .filter(|row| !row.is_group)
            .map(|row| row.path.to_string());
        write_selected_paths(&window, &selected.collect());
    });
}

fn select(
    window: &PlaybackHistoryWindow,
    anchor: &Anchor,
    path: SharedString,
    index: usize,
    keys: SelectionKeys,
) {
    let SelectionKeys { add: extend, range } = keys;
    let rows = window.get_rows();
    let mut selected = if extend {
        read_selected_paths(window)
    } else {
        HashSet::new()
    };
    let start = if range {
        anchor.borrow().as_ref().and_then(|reference| {
            rows.iter()
                .position(|row| !row.is_group && row.path == *reference)
        })
    } else {
        None
    };
    if let Some(start) = start {
        let start_index = start.min(index);
        let end_index = start.max(index);
        selected.extend((start_index..=end_index).filter_map(|index| {
            rows.row_data(index)
                .filter(|row| !row.is_group)
                .map(|row| row.path.to_string())
        }));
    } else {
        if !extend || range || !selected.remove(path.as_str()) {
            selected.insert(path.to_string());
        }
        *anchor.borrow_mut() = Some(path.clone());
    }
    window.set_selected_path(path);
    window.set_focused_group(SharedString::default());
    write_selected_paths(window, &selected);
}

pub(super) fn reveal_focused_group(window: &PlaybackHistoryWindow) -> bool {
    let focused = window.get_focused_group();
    let rows = window.get_rows();
    if let Some(index) = group_index(&rows, &focused) {
        reveal(window, index);
        true
    } else {
        false
    }
}

fn group_index(rows: &ModelRc<PlaybackHistoryRow>, group: &str) -> Option<usize> {
    if group.is_empty() {
        return None;
    }
    rows.iter()
        .position(|row| row.is_group && row.group_key == group)
}

fn reveal(window: &PlaybackHistoryWindow, index: usize) {
    if let Ok(index) = i32::try_from(index) {
        window.invoke_reveal_row(index);
    }
}

fn focus_group(
    window: &PlaybackHistoryWindow,
    anchor: &Anchor,
    row: PlaybackHistoryRow,
    index: usize,
) {
    window.set_focused_group(row.group_key);
    window.set_selected_path(SharedString::default());
    *anchor.borrow_mut() = None;
    write_selected_paths(window, &HashSet::new());
    reveal(window, index);
}

fn navigate(
    window: &PlaybackHistoryWindow,
    anchor: &Anchor,
    direction: Navigation,
    range: bool,
    page: i32,
) {
    let rows = window.get_rows();
    let focused = window.get_focused_group();
    let current = if focused.is_empty() {
        let path = window.get_selected_path();
        rows.iter()
            .position(|row| !row.is_group && row.path == path)
    } else {
        group_index(&rows, &focused)
    };
    if matches!(direction, Navigation::Expand | Navigation::Collapse) {
        if let Some(index) = current {
            navigate_disclosure(
                window,
                anchor,
                &rows,
                index,
                direction == Navigation::Expand,
            );
        }
        return;
    }
    let media_only = range || matches!(direction, Navigation::First | Navigation::Last);
    let mut candidates: Vec<_> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| (!media_only || !row.is_group).then_some(index))
        .collect();
    if candidates.is_empty() && !range && media_only {
        candidates.extend(0..rows.row_count());
    }
    let Some(index) = linear_target(&candidates, current, direction, page.max(1) as usize) else {
        return;
    };
    if let Some(row) = rows.row_data(index) {
        if row.is_group {
            focus_group(window, anchor, row, index);
        } else {
            select(
                window,
                anchor,
                row.path,
                index,
                SelectionKeys {
                    range: range && focused.is_empty(),
                    ..SelectionKeys::PLAIN
                },
            );
            reveal(window, index);
        }
    }
}

fn linear_target(
    rows: &[usize],
    current: Option<usize>,
    direction: Navigation,
    page: usize,
) -> Option<usize> {
    let first = *rows.first()?;
    let last = *rows.last()?;
    Some(match (direction, current) {
        (Navigation::First, _) | (Navigation::Next | Navigation::PageDown, None) => first,
        (Navigation::Last, _) | (Navigation::Previous | Navigation::PageUp, None) => last,
        (Navigation::Previous, Some(index)) => rows
            .iter()
            .rev()
            .copied()
            .find(|&row| row < index)
            .unwrap_or(first),
        (Navigation::Next, Some(index)) => rows
            .iter()
            .copied()
            .find(|&row| row > index)
            .unwrap_or(last),
        (Navigation::PageUp, Some(index)) => rows
            .iter()
            .rev()
            .copied()
            .find(|&row| row <= index.saturating_sub(page))
            .unwrap_or(first),
        (Navigation::PageDown, Some(index)) => rows
            .iter()
            .copied()
            .find(|&row| row >= index.saturating_add(page))
            .unwrap_or(last),
        (Navigation::Expand | Navigation::Collapse, _) => return None,
    })
}

fn navigate_disclosure(
    window: &PlaybackHistoryWindow,
    anchor: &Anchor,
    rows: &ModelRc<PlaybackHistoryRow>,
    index: usize,
    expand: bool,
) {
    let Some(row) = rows.row_data(index) else {
        return;
    };
    if row.is_group {
        if row.collapsed == expand {
            window.invoke_toggle_group(row.group_key);
        } else if expand
            && let Some(child) = rows.row_data(index + 1)
            && !child.is_group
            && child.group_key == row.group_key
        {
            select(window, anchor, child.path, index + 1, SelectionKeys::PLAIN);
            reveal(window, index + 1);
        }
    } else if !expand
        && let Some(parent) = group_index(rows, &row.group_key)
        && let Some(header) = rows.row_data(parent)
    {
        focus_group(window, anchor, header, parent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use i_slint_backend_testing::testing_backend::mock_elapsed_time;
    use i_slint_backend_testing::{AccessibleRole, ElementHandle};
    use riina_ui::PlaybackHistoryAction;
    use slint::{
        LogicalPosition, LogicalSize,
        platform::{Key, PointerEventButton, WindowEvent},
    };

    #[test]
    fn keyboard_range_uses_the_original_path_after_rows_shift() -> Result<(), slint::PlatformError>
    {
        i_slint_backend_testing::init_no_event_loop();
        let window = PlaybackHistoryWindow::new()?;
        let anchor = Anchor::default();
        connect(&window, &anchor);
        let row = |path: &str, available| PlaybackHistoryRow {
            path: path.into(),
            label: path.into(),
            available,
            local_file: available && path != "new",
            local_folder: available && path == "new",
            ..Default::default()
        };
        let group = |key: &str| PlaybackHistoryRow {
            is_group: true,
            group_key: key.into(),
            ..Default::default()
        };
        window.set_rows(riina_ui::row_model(vec![
            group("first"),
            row("one", true),
            group("second"),
            row("two", false),
            row("three", true),
        ]));
        window.invoke_navigate(Navigation::Next, false, 4);
        assert_eq!(window.get_focused_group(), "first");
        window.invoke_navigate(Navigation::Next, false, 4);
        window.invoke_navigate(Navigation::Next, false, 4);
        assert_eq!(window.get_focused_group(), "second");
        assert!(read_selected_paths(&window).is_empty());
        window.invoke_navigate(Navigation::Next, false, 4);
        assert_eq!(read_selected_paths(&window), HashSet::from(["two".into()]));
        assert!(!window.get_has_playable_selection());

        window.set_rows(riina_ui::row_model(vec![
            group("first"),
            row("new", true),
            row("one", true),
            group("second"),
            row("two", false),
            row("three", true),
        ]));
        window.invoke_navigate(Navigation::Next, true, 4);
        assert_eq!(
            read_selected_paths(&window),
            ["two".into(), "three".into()].into()
        );
        assert!(window.get_has_playable_selection() && window.get_has_local_selection());
        assert_eq!(window.get_selected_menu_row(), 5);
        let model = window.get_rows();
        let mut updated = model.iter().collect::<Vec<_>>();
        updated[5].progress = "00:13".into();
        super::super::publish_rows(&window, updated);
        assert_eq!(model.row_data(5).unwrap().progress, "00:13");
        assert!(model.row_data(5).unwrap().selected);
        window.invoke_navigate(Navigation::PageUp, false, 4);
        assert_eq!(window.get_selected_path(), "new");
        assert_eq!(window.get_selected_menu_row(), 1);
        assert!(window.get_has_playable_selection() && window.get_has_local_selection());

        window.show()?;
        ElementHandle::find_by_accessible_label(&window, "three")
            .find(|row| row.accessible_role() == Some(AccessibleRole::ListItem))
            .unwrap()
            .invoke_accessible_default_action();
        assert_eq!(window.get_selected_path(), "three");
        let observed = Rc::new(RefCell::new(Vec::new()));
        let capture = observed.clone();
        window
            .on_context_action(move |action, clicked| capture.borrow_mut().push((action, clicked)));
        for (key, action) in [
            (Key::Return, PlaybackHistoryAction::Play),
            (Key::Delete, PlaybackHistoryAction::Remove),
        ] {
            let text: SharedString = key.into();
            window
                .window()
                .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            window
                .window()
                .dispatch_event(WindowEvent::KeyPressRepeated { text: text.clone() });
            window
                .window()
                .dispatch_event(WindowEvent::KeyReleased { text });
            assert_eq!(
                observed.borrow().as_slice(),
                &[(action, SharedString::default())]
            );
            observed.borrow_mut().clear();
        }
        window.hide()?;
        Ok(())
    }

    #[test]
    fn keyboard_can_reopen_one_group_in_a_collapsed_outline() -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let window = PlaybackHistoryWindow::new()?;
        connect(&window, &Anchor::default());
        let records = |open: bool| {
            let mut rows = vec![
                PlaybackHistoryRow {
                    group_key: "first".into(),
                    label: "First group".into(),
                    is_group: true,
                    collapsed: true,
                    ..Default::default()
                },
                PlaybackHistoryRow {
                    group_key: "second".into(),
                    label: "Second group".into(),
                    is_group: true,
                    collapsed: !open,
                    ..Default::default()
                },
            ];
            if open {
                rows.push(PlaybackHistoryRow {
                    group_key: "second".into(),
                    label: "History clip".into(),
                    path: "clip.avi".into(),
                    available: true,
                    ..Default::default()
                });
            }
            rows
        };
        window.set_rows(riina_ui::row_model(records(false)));
        let weak = window.as_weak();
        window.on_toggle_group(move |key| {
            let window = weak.upgrade().unwrap();
            assert_eq!(key, "second");
            let open = window.get_rows().row_data(1).unwrap().collapsed;
            super::super::publish_rows(&window, records(open));
        });
        window.show()?;
        let press = |key: Key| {
            let text: SharedString = key.into();
            window
                .window()
                .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            window
                .window()
                .dispatch_event(WindowEvent::KeyReleased { text });
        };
        press(Key::DownArrow);
        press(Key::DownArrow);
        assert_eq!(window.get_focused_group(), "second");
        assert!(read_selected_paths(&window).is_empty());

        press(Key::RightArrow);
        assert_eq!(window.get_rows().row_count(), 3);
        assert_eq!(window.get_focused_group(), "second");
        press(Key::RightArrow);
        assert_eq!(window.get_selected_path(), "clip.avi");
        assert!(window.get_focused_group().is_empty());

        press(Key::LeftArrow);
        assert_eq!(window.get_focused_group(), "second");
        assert!(read_selected_paths(&window).is_empty());
        press(Key::LeftArrow);
        assert_eq!(window.get_rows().row_count(), 2);
        press(Key::Return);
        assert_eq!(window.get_rows().row_count(), 3);
        assert!(window.get_rows().row_data(0).unwrap().collapsed);
        window.hide()?;
        Ok(())
    }

    #[test]
    fn large_history_materializes_visible_rows_and_reveals_selection_and_titles()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let window = PlaybackHistoryWindow::new()?;
        connect(&window, &Anchor::default());
        let long_title = "An archive title long enough to need a tooltip ".repeat(4);
        let archive_size = 2_048;
        let rows = (0..archive_size)
            .map(|index| PlaybackHistoryRow {
                path: format!("record-{index}").into(),
                label: if index + 1 == archive_size {
                    long_title.as_str().into()
                } else {
                    format!("History record {index}").into()
                },
                available: true,
                ..PlaybackHistoryRow::default()
            })
            .collect::<Vec<_>>();
        window.set_rows(riina_ui::row_model(rows));
        let surface = window.window();
        surface.set_size(LogicalSize::new(720.0, 400.0));
        window.show()?;
        let materialized =
            || ElementHandle::find_by_element_id(&window, "HistoryOutline::media-target").count();
        assert!((1..40).contains(&materialized()));

        let last = || {
            ElementHandle::find_by_accessible_label(&window, long_title.as_str())
                .find(|item| item.accessible_role() == Some(AccessibleRole::ListItem))
        };
        assert!(last().is_none());
        window.invoke_navigate(Navigation::Last, false, 5);
        let item = last().ok_or("End did not reveal the last record")?;
        assert_eq!(item.accessible_item_selected(), Some(true));
        assert!(item.absolute_position().y + item.size().height <= 400.0);
        assert!((1..40).contains(&materialized()));

        let origin = item.absolute_position();
        let position = LogicalPosition::new(origin.x + 60.0, origin.y + 23.0);
        surface.dispatch_event(WindowEvent::PointerMoved { position });
        mock_elapsed_time(600);
        assert!(
            ElementHandle::find_by_element_id(&window, "PlayerTooltip::label")
                .next()
                .is_some()
        );
        window.set_selected_path("".into());
        surface.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        surface.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        assert_eq!(window.get_selected_path(), "record-2047");

        window.invoke_navigate(Navigation::First, false, 5);
        assert_eq!(window.get_selected_path(), "record-0");
        assert!(last().is_none());
        window.hide()?;
        Ok(())
    }
}
