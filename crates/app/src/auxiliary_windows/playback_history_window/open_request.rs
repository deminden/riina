//! Recheck historical references without blocking the outline or its window owner.
use super::{availability::LocalSource, outline::path_from_reference};
use crate::auxiliary_windows::WindowError;
use std::path::PathBuf;

pub(super) enum Intent {
    DoubleClick { preferences_path: PathBuf },
    Play,
    PlayInNewWindow,
}

impl Intent {
    pub(super) fn reuse_current_player(&self) -> Result<bool, WindowError> {
        match self {
            Self::DoubleClick { preferences_path } => {
                let preferences = crate::preference_load::read_usable(preferences_path)
                    .map_err(WindowError::message)?;
                Ok(!preferences.allow_multiple_windows)
            }
            Self::Play => Ok(true),
            Self::PlayInNewWindow => Ok(false),
        }
    }
}

pub(super) struct Prepared {
    pub(super) paths: Vec<String>,
    pub(super) missing_local_source: bool,
}

pub(super) fn prepare(references: Vec<String>, cancelled: impl Fn() -> bool) -> Option<Prepared> {
    let mut prepared = Prepared {
        paths: Vec::with_capacity(references.len()),
        missing_local_source: false,
    };
    for reference in references {
        if cancelled() {
            return None;
        }
        if let Some(path) = path_from_reference(&reference) {
            if LocalSource::read(&path) == LocalSource::Unavailable {
                prepared.missing_local_source = true;
            } else if let Ok(path) = path.into_os_string().into_string() {
                prepared.paths.push(path);
            }
        } else if !reference.contains('\0')
            && url::Url::parse(&reference).is_ok_and(|url| url.scheme() != "file")
        {
            prepared.paths.push(reference);
        }
    }
    (!cancelled()).then_some(prepared)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn history_actions_keep_the_parent_of_a_linked_directory() -> std::io::Result<()> {
        use std::{fs, os::unix::fs::symlink};

        let tree = riina_test_support::TempDir::new("history-linked-parent")?;
        let root = tree.path();
        fs::create_dir_all(root.join("shows/season"))?;
        symlink(root.join("shows/season"), root.join("current"))?;
        let name = "Episode #2%20.mkv";
        let played = root.join("current/..").join(name);
        fs::write(root.join("shows").join(name), "played")?;
        fs::write(root.join(name), "other")?;
        let reference = url::Url::from_file_path(&played).unwrap().to_string();

        // Reveal and Move to Trash use the same path as the Open action.
        let target = path_from_reference(&reference).unwrap();
        assert_eq!(fs::read_to_string(&target)?, "played");
        let opened = prepare(vec![reference.clone()], || false).unwrap();
        assert_eq!(opened.paths, [played.to_str().unwrap()]);

        fs::rename(played, root.join("moved.mkv"))?;
        let missing = prepare(vec![reference], || false).unwrap();
        assert!(missing.missing_local_source);
        assert!(missing.paths.is_empty());
        Ok(())
    }

    #[test]
    fn history_actions_reject_invalid_local_urls() {
        let path = std::env::temp_dir().join("clip.mkv");
        let url = url::Url::from_file_path(path).unwrap();
        for suffix in ["#part", "?query", "%zz", "%00"] {
            let reference = format!("{url}{suffix}");
            assert!(path_from_reference(&reference).is_none(), "{reference}");
        }
    }

    #[test]
    fn preparation_decodes_local_sources_and_skips_removed_rows_in_place() {
        let tree = riina_test_support::TempDir::new("history-open-request").unwrap();
        let local = tree.path().join("episode #6.avi");
        std::fs::write(&local, []).unwrap();
        let local_url = url::Url::from_file_path(&local).unwrap().to_string();
        let folder = tree.path().join("episodes #7 to #10");
        std::fs::create_dir(&folder).unwrap();
        let folder_url = url::Url::from_file_path(&folder).unwrap().to_string();
        let gone = tree
            .path()
            .join("gone.avi")
            .into_os_string()
            .into_string()
            .unwrap();
        let remote = "https://media.example/episode%207.avi?list=two";
        let refs = vec![remote.into(), gone, local_url, folder_url];

        assert!(prepare(refs.clone(), || true).is_none());
        let prepared = prepare(refs, || false).unwrap();
        assert!(prepared.missing_local_source);
        assert_eq!(
            prepared.paths,
            [remote, local.to_str().unwrap(), folder.to_str().unwrap()]
        );
    }
}
