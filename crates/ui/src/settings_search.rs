use crate::PreferencesSearchResult;

/// Assign logical bounds shared by result painting, hit testing and selection reveal.
pub fn layout_settings_search_results(results: &mut [PreferencesSearchResult]) {
    let mut top = 0.0;
    for row in results {
        row.row_top = top;
        row.row_height = if row.is_header {
            38.0
        } else if row.parent_name.is_empty() {
            25.0
        } else {
            46.0
        };
        top += row.row_height;
    }
}
