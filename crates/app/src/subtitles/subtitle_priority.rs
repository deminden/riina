//! Count subtitle discovery keywords in candidate filenames.

use std::path::Path;

pub(crate) fn priority_occurrences(path: &Path, keywords: &[String]) -> usize {
    let filename = path
        .file_stem()
        .or_else(|| path.file_name())
        .unwrap_or_default()
        .to_string_lossy();
    keywords
        .iter()
        .map(|keyword| filename.match_indices(keyword).count())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::priority_occurrences;
    use std::path::Path;

    #[test]
    fn priority_occurrences_ignore_directories_and_extensions() {
        let keywords = vec!["forced".to_owned(), "srt".to_owned()];
        assert_eq!(
            priority_occurrences(Path::new("C:/forced/Movie.en.srt"), &keywords),
            0
        );
        assert_eq!(
            priority_occurrences(Path::new("C:/captions/Movie.en.FORCED.srt"), &keywords),
            0
        );
        assert_eq!(
            priority_occurrences(Path::new("C:/captions/Movie.en.forced.srt"), &keywords),
            1
        );
    }
}
