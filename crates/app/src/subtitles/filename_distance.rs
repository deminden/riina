//! Bounded grapheme edit distance shared by subtitle filename matchers.
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn edit_distance_bounded(left: &str, right: &str, limit: usize) -> Option<usize> {
    let left = left.graphemes(true).collect::<Vec<_>>();
    let right = right.graphemes(true).collect::<Vec<_>>();
    if left.len().abs_diff(right.len()) > limit {
        return None;
    }
    let unreachable = limit.saturating_add(1);
    let mut previous = vec![unreachable; right.len() + 1];
    for (index, value) in previous
        .iter_mut()
        .enumerate()
        .take(limit.min(right.len()) + 1)
    {
        *value = index;
    }
    for (left_index, left_grapheme) in left.iter().enumerate() {
        let row = left_index + 1;
        let start = row.saturating_sub(limit).max(1);
        let end = (row + limit).min(right.len());
        let mut current = vec![unreachable; right.len() + 1];
        if row <= limit {
            current[0] = row;
        }
        for column in start..=end {
            current[column] = (previous[column].saturating_add(1))
                .min(current[column - 1].saturating_add(1))
                .min(
                    previous[column - 1]
                        .saturating_add(usize::from(left_grapheme != &right[column - 1])),
                );
        }
        if current.iter().copied().min().unwrap_or(unreachable) > limit {
            return None;
        }
        previous = current;
    }
    let distance = previous[right.len()];
    (distance <= limit).then_some(distance)
}
