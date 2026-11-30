//! Plan a sort against the observed order in O(n log n).

use super::{PlaylistSort, sorted_ids};
use crate::PlaylistEntry;
use std::collections::HashMap;

pub(crate) fn sorted_moves(
    entries: &[PlaylistEntry],
    sort: PlaylistSort,
) -> Option<Vec<(usize, usize)>> {
    let positions: HashMap<_, _> = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| (entry.id, index))
        .collect();
    if positions.len() != entries.len() {
        return None;
    }

    let mut pending = PendingPositions::new(entries.len());
    let mut moves = Vec::new();
    for (target, id) in sorted_ids(entries, sort).into_iter().enumerate() {
        // The already sorted prefix grows by one. The remaining entries are
        // still in their original relative order, even after a native move.
        let source = target + pending.remove_and_rank(*positions.get(&id)?);
        if source != target {
            moves.push((source, target));
        }
    }
    Some(moves)
}

// A Fenwick tree counts pending entries before any original position.
struct PendingPositions(Vec<usize>);

impl PendingPositions {
    fn new(count: usize) -> Self {
        // With one entry per position, each node starts at its span's size.
        Self((0..=count).map(usize::isolate_lowest_one).collect())
    }

    fn remove_and_rank(&mut self, index: usize) -> usize {
        let mut rank = 0;
        let mut prefix = index;
        while prefix != 0 {
            rank += self.0[prefix];
            prefix &= prefix - 1;
        }
        let mut node = index + 1;
        while node < self.0.len() {
            self.0[node] -= 1;
            node += node.isolate_lowest_one();
        }
        rank
    }
}
