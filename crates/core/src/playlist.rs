//! Deterministic playlist ordering for the sidebar sorting actions.
use icu_normalizer::ComposingNormalizerBorrowed;
use std::collections::HashSet;

use crate::PlaylistEntry;
mod file_reference;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistSort {
    FilenameAscending,
    FilenameDescending,
    PathAscending,
    PathDescending,
}

/// Convert a drop insertion slot into the resulting row index after removing its source.
pub fn drop_destination(source: usize, insertion_slot: usize, row_count: usize) -> Option<usize> {
    if row_count == 0 || source >= row_count || insertion_slot > row_count {
        return None;
    }
    Some(insertion_slot.saturating_sub(usize::from(insertion_slot > source)))
}

/// mpv's playlist-move destination counts the source row until the move completes.
pub fn move_command_target(source: usize, destination: usize) -> usize {
    destination + usize::from(destination > source)
}

/// Plan stable, ordered moves for a selection dropped at a playlist insertion slot.
pub fn reorder_selection(
    entries: &[i64],
    selected: &[i64],
    insertion_slot: usize,
) -> Option<Vec<(usize, usize)>> {
    if insertion_slot > entries.len() {
        return None;
    }

    let targets = selected.iter().copied().collect::<HashSet<_>>();
    let selected_entries = entries
        .iter()
        .copied()
        .filter(|id| targets.contains(id))
        .collect::<Vec<_>>();
    if targets.is_empty()
        || targets.len() != selected.len()
        || selected_entries.len() != targets.len()
    {
        return None;
    }

    // The first unselected row at or after the insertion slot stays in place
    // relative to the other unselected rows and anchors the entire move batch.
    let anchor = entries[insertion_slot..]
        .iter()
        .find(|id| !targets.contains(id));
    let end = anchor
        .and_then(|anchor| entries.iter().position(|id| id == anchor))
        .unwrap_or(entries.len());
    if end
        .checked_sub(selected_entries.len())
        .is_some_and(|start| entries[start..end] == selected_entries)
    {
        return Some(Vec::new());
    }

    let mut current = entries.to_vec();
    let mut moves = Vec::new();
    for id in selected_entries {
        let source = current.iter().position(|entry| *entry == id)?;
        let slot = anchor
            .and_then(|anchor| current.iter().position(|id| id == anchor))
            .unwrap_or(current.len());
        let destination = drop_destination(source, slot, current.len())?;
        if source == destination {
            continue;
        }
        moves.push((source, move_command_target(source, destination)));
        let entry = current.remove(source);
        current.insert(destination, entry);
    }
    Some(moves)
}

/// Decode newline-separated clipboard references without splitting spaces inside paths.
pub fn clipboard_references(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(clipboard_reference)
        .collect()
}

/// Read one native clipboard entry, where newlines can belong to a path.
pub fn clipboard_reference(reference: &str) -> Option<String> {
    if reference.is_empty() || reference.contains('\0') {
        return None;
    }
    if reference
        .split_once(':')
        .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("file"))
    {
        file_reference::clipboard_path(reference)
    } else if crate::media_reference::is_network_url_candidate(reference) {
        crate::stream_address::stream_address(reference)
            .ok()
            .map(|address| address.url.into_owned())
    } else {
        Some(reference.to_owned())
    }
}

impl PlaylistSort {
    fn descending(self) -> bool {
        matches!(self, Self::FilenameDescending | Self::PathDescending)
    }

    fn by_path(self) -> bool {
        matches!(self, Self::PathAscending | Self::PathDescending)
    }
}

pub fn sorted_ids(entries: &[PlaylistEntry], sort: PlaylistSort) -> Vec<i64> {
    // Swift compares strings in canonical Unicode order. Normalize only the
    // sort key so mpv still receives the observed filename and entry identity.
    let normalizer = ComposingNormalizerBorrowed::new_nfc();
    let mut ordered = entries
        .iter()
        .map(|entry| {
            let key = if sort.by_path() {
                &entry.filename
            } else {
                entry.display_name()
            };
            (normalizer.normalize(key), entry.id)
        })
        .collect::<Vec<_>>();
    ordered.sort_by(|(left, _), (right, _)| {
        if sort.descending() {
            right.cmp(left)
        } else {
            left.cmp(right)
        }
    });
    ordered.into_iter().map(|(_, id)| id).collect()
}

#[cfg(test)]
mod tests {
    use super::{
        PlaylistSort, drop_destination, move_command_target, reorder_selection, sorted_ids,
    };
    use crate::PlaylistEntry;

    #[test]
    fn clipboard_entries_keep_native_paths_and_decode_file_urls_individually() {
        let local = "#recording\npart2.mkv";
        assert_eq!(super::clipboard_reference(local).as_deref(), Some(local));
        assert_eq!(
            super::clipboard_reference("file:///media/clip%0A%23two.mkv").as_deref(),
            Some("/media/clip\n#two.mkv")
        );
        assert!(super::clipboard_reference("bad\0name.avi").is_none());
        assert_eq!(
            super::clipboard_references(concat!(
                "# comment\r\nfile:///media/clip%0A%23two.mkv\n",
                "https://münchen.example/片 one.mkv?sig=A%2fb+Z\nnext.avi\nhttps://\n"
            )),
            [
                "/media/clip\n#two.mkv",
                "https://xn--mnchen-3ya.example/%E7%89%87%20one.mkv?sig=A%2fb+Z",
                "next.avi"
            ],
        );
    }

    fn entry(id: i64, filename: &str, title: Option<&str>) -> PlaylistEntry {
        PlaylistEntry {
            id,
            filename: filename.into(),
            title: title.map(str::to_owned),
            current: id == 2,
            playing: id == 2,
        }
    }

    fn entries() -> Vec<PlaylistEntry> {
        vec![
            entry(1, "D:/media/zeta.mkv", None),
            entry(2, "D:/media/alpha.mkv", Some("Zed title")),
            entry(3, "https://example.test/stream", None),
            entry(4, "C:/media/beta.mkv", Some("Alpha title")),
        ]
    }

    #[test]
    fn filename_sort_uses_display_titles_and_keeps_entry_identity() {
        assert_eq!(
            sorted_ids(&entries(), PlaylistSort::FilenameAscending),
            [4, 2, 3, 1]
        );
        assert_eq!(
            sorted_ids(&entries(), PlaylistSort::FilenameDescending),
            [1, 3, 2, 4]
        );
    }

    #[test]
    fn path_sort_uses_full_filenames_and_keeps_entry_identity() {
        assert_eq!(
            sorted_ids(&entries(), PlaylistSort::PathAscending),
            [4, 2, 1, 3]
        );
        assert_eq!(
            sorted_ids(&entries(), PlaylistSort::PathDescending),
            [3, 1, 2, 4]
        );
    }

    #[test]
    fn filename_and_path_sorts_keep_equivalent_unicode_keys_together() {
        let titles = [
            entry(1, "videos/a.mkv", Some("Cafe\u{301}")),
            entry(2, "videos/Cafeteria.mkv", None),
            entry(3, "videos/b.mkv", Some("Café")),
        ];
        assert_eq!(
            sorted_ids(&titles, PlaylistSort::FilenameAscending),
            [2, 1, 3]
        );
        assert_eq!(
            sorted_ids(&titles, PlaylistSort::FilenameDescending),
            [1, 3, 2]
        );

        let paths = [
            entry(1, "Cafe\u{301}/clip.mkv", None),
            entry(2, "Cafeteria/clip.mkv", None),
            entry(3, "Café/clip.mkv", None),
        ];
        assert_eq!(sorted_ids(&paths, PlaylistSort::PathAscending), [2, 1, 3]);
        assert_eq!(sorted_ids(&paths, PlaylistSort::PathDescending), [1, 3, 2]);
    }

    #[test]
    fn drop_slots_resolve_to_final_indices_after_source_removal() {
        assert_eq!(drop_destination(0, 3, 4), Some(2));
        assert_eq!(drop_destination(3, 0, 4), Some(0));
        assert_eq!(drop_destination(1, 4, 4), Some(3));
        assert_eq!(drop_destination(2, 2, 4), Some(2));
        assert_eq!(drop_destination(2, 3, 4), Some(2));
    }

    #[test]
    fn drop_slots_reject_out_of_range_rows_and_slots() {
        assert_eq!(drop_destination(0, 0, 0), None);
        assert_eq!(drop_destination(4, 0, 4), None);
        assert_eq!(drop_destination(0, 5, 4), None);
    }

    #[test]
    fn move_command_target_accounts_for_the_source_row() {
        assert_eq!(move_command_target(0, 2), 3);
        assert_eq!(move_command_target(3, 0), 0);
        assert_eq!(move_command_target(2, 2), 2);
    }

    #[test]
    fn multi_selection_reorder_preserves_order_and_drop_slot() {
        let entries = [10, 20, 30, 40, 50, 60];
        let moves = reorder_selection(&entries, &[20, 40], 5).unwrap();
        let mut reordered = entries.to_vec();
        for (from, command_target) in moves {
            let destination = command_target - usize::from(command_target > from);
            let entry = reordered.remove(from);
            reordered.insert(destination, entry);
        }
        assert_eq!(reordered, [10, 30, 50, 20, 40, 60]);
    }

    #[test]
    fn multi_selection_reorder_matches_stable_drop_order_for_small_playlists() {
        for length in 1..=6 {
            let entries = (0..length as i64).collect::<Vec<_>>();
            for mask in 1..(1 << length) {
                let selected = entries
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| mask & (1 << index) != 0)
                    .map(|(_, id)| *id)
                    .collect::<Vec<_>>();
                for insertion_slot in 0..=length {
                    let moves = reorder_selection(&entries, &selected, insertion_slot).unwrap();
                    let mut actual = entries.clone();
                    for (from, command_target) in moves {
                        let destination = command_target - usize::from(command_target > from);
                        let entry = actual.remove(from);
                        assert!(selected.contains(&entry));
                        actual.insert(destination, entry);
                    }

                    let mut expected = entries
                        .iter()
                        .copied()
                        .filter(|id| !selected.contains(id))
                        .collect::<Vec<_>>();
                    let destination = insertion_slot
                        - entries[..insertion_slot]
                            .iter()
                            .filter(|id| selected.contains(id))
                            .count();
                    expected.splice(destination..destination, selected.iter().copied());
                    assert_eq!(
                        actual, expected,
                        "length={length}, mask={mask}, slot={insertion_slot}"
                    );
                }
            }
        }
    }

    #[test]
    fn multi_selection_drop_inside_selection_is_a_noop() {
        assert_eq!(reorder_selection(&[1, 2, 3, 4], &[2, 3], 2), Some(vec![]));
    }

    #[test]
    fn multi_selection_rejects_missing_or_duplicate_identity() {
        assert_eq!(reorder_selection(&[1, 2], &[3], 0), None);
        assert_eq!(reorder_selection(&[1, 2], &[1, 1, 2], 0), None);
        assert_eq!(reorder_selection(&[1, 2], &[1], 3), None);
    }
}
