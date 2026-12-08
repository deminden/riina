use super::*;
use std::io::Write;

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    writer
        .add_symlink("link.srt", "Episode.srt", options)
        .unwrap();
    for (name, data) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn keeps_each_supported_member_and_pairs_only_sibling_vobsub_files() {
    let mut files = Files::default();
    files
        .add(
            "first.zip",
            archive(&[
                ("../escape.srt", b"skip"),
                ("Extras/readme.txt", b"skip this too"),
                ("First/Episode.sub", b"packets"),
                ("Episode.srt", b"English"),
                ("Another/Episode.idx", b"unpaired index"),
                ("First/Episode.idx", b"index"),
                ("Second/Other.idx", b"unpaired index"),
            ]),
        )
        .unwrap();
    files
        .add(
            "second.zip",
            archive(&[("Second/Other.sub", b"different download")]),
        )
        .unwrap();
    files.add("Episode.ASS", b"Spanish".to_vec()).unwrap();
    assert_eq!(
        files.finish().unwrap(),
        [
            Download::Single {
                name: "Episode.srt".into(),
                data: b"English".to_vec()
            },
            Download::VobSub {
                name: "Episode.idx".into(),
                index: b"index".to_vec(),
                packets: b"packets".to_vec()
            },
            Download::Single {
                name: "Episode.ASS".into(),
                data: b"Spanish".to_vec()
            },
        ]
    );
}

#[test]
fn rejects_invalid_empty_and_oversized_sets() {
    let mut files = Files::default();
    assert!(files.add("invalid.zip", b"not a zip".to_vec()).is_err());
    files
        .add("extras.zip", archive(&[("readme.txt", b"empty of tracks")]))
        .unwrap();
    assert!(files.finish().is_err());

    let mut files = Files {
        uncompressed: MAX_SET_BYTES - 2,
        ..Files::default()
    };
    assert!(files.add("over.srt", b"123".to_vec()).is_err());
    assert!(
        files
            .add("over.zip", archive(&[("over.srt", b"123")]))
            .is_err()
    );
    assert_eq!(files.uncompressed, MAX_SET_BYTES - 2);
}

#[test]
fn file_set_errors_keep_their_text() {
    let mut files = Files::default();
    assert_eq!(
        files.add("a.srt", Vec::new()).unwrap_err().to_string(),
        "Assrt returned an empty subtitle file."
    );
    assert_eq!(
        files
            .add("a.zip", b"PK\x03\x04broken".to_vec())
            .unwrap_err()
            .to_string(),
        "Assrt returned an invalid subtitle ZIP archive."
    );
    assert_eq!(
        Files::default().finish().unwrap_err().to_string(),
        "Assrt's download contains no supported subtitle files or complete VobSub pairs."
    );
}
