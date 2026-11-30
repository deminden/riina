use super::*;

#[test]
fn each_index_and_sidecar_share_a_unique_stem() {
    let temp = riina_test_support::TempDir::new("subtitle-pair-cache").unwrap();
    let name = safe_file_name(r"folder\Episode.idx");
    let first = save_at(temp.path(), &name, b"first index", Some(b"first packets")).unwrap();
    let second = save_at(temp.path(), &name, b"second index", Some(b"second packets")).unwrap();
    assert_ne!(first, second);
    assert!(
        first
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("-Episode.idx")
    );
    assert_eq!(std::fs::read(&first).unwrap(), b"first index");
    assert_eq!(
        std::fs::read(first.with_extension("sub")).unwrap(),
        b"first packets"
    );
    assert_eq!(
        std::fs::read(second.with_extension("sub")).unwrap(),
        b"second packets"
    );
}
