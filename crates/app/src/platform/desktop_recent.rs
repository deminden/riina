//! Resolve paths and serialize desktop recent-file edits off the player event loop.
#[cfg(target_os = "linux")]
use super::unix::recent_documents as native;
#[cfg(target_os = "windows")]
use super::windows::recent_documents as native;
use riina_core::sync::lock;
use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
    sync::{Condvar, Mutex},
    time::Duration,
};

static PENDING: Mutex<Pending> = Mutex::new(Pending {
    batches: VecDeque::new(),
    resolved: VecDeque::new(),
    revision: 0,
    resolving: false,
    writing: false,
    clear_requested: false,
    clearing: false,
});
static CLEAR_FINISHED: Condvar = Condvar::new();

#[derive(Default)]
struct Pending {
    batches: VecDeque<Vec<PathBuf>>,
    resolved: VecDeque<Vec<PathBuf>>,
    revision: u64,
    resolving: bool,
    writing: bool,
    clear_requested: bool,
    clearing: bool,
}

enum Edit {
    Register(Vec<PathBuf>),
    Clear,
}

/// Add opened media to the platform's recent documents.
pub(crate) fn remember_recent_documents<'a>(
    references: impl IntoIterator<Item = &'a str>,
) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    if !native::observe_gtk_recording_policy() {
        return Ok(());
    }

    let paths = references
        .into_iter()
        .filter_map(crate::file_actions::local_media_path)
        .collect::<Vec<_>>();
    if paths.is_empty() {
        return Ok(());
    }

    let mut pending = lock(&PENDING);
    pending.batches.push_back(paths);
    if !pending.resolving {
        if let Err(error) = crate::background::spawn_named("resolve-desktop-recents", resolve) {
            pending.batches.clear();
            return Err(error);
        }
        pending.resolving = true;
    }
    Ok(())
}

/// Clear this application's native recent-document list where the OS supports it.
pub(crate) fn clear_recent_documents() -> io::Result<()> {
    let mut pending = lock(&PENDING);
    pending.request_clear();
    start_writer(&mut pending)
}

pub(crate) fn finish_recent_document_clears() {
    let pending = lock(&PENDING);
    let (pending, expired) = CLEAR_FINISHED
        .wait_timeout_while(pending, Duration::from_secs(2), |pending| {
            pending.writing && (pending.clear_requested || pending.clearing)
        })
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    drop(pending);
    if expired.timed_out() {
        crate::diagnostics::warn!(
            "The system recent-file list is still clearing at application exit"
        );
    }
}

fn resolve() {
    loop {
        let batch = lock(&PENDING).next_batch();
        let Some((revision, paths)) = batch else {
            break;
        };
        let files = paths
            .iter()
            .take_while(|_| lock(&PENDING).revision == revision)
            .filter_map(|path| resolved_file(path))
            .collect::<Vec<_>>();
        let mut pending = lock(&PENDING);
        if pending.accept_resolved(revision, files)
            && let Err(error) = start_writer(&mut pending)
        {
            crate::diagnostics::warn!("Could not queue system recent documents: {error}");
        }
    }
}

fn resolved_file(path: &Path) -> Option<PathBuf> {
    // Windows spells canonical paths differently from the paths under which
    // Riina and mpv remember a file's playback position.
    #[cfg(target_os = "windows")]
    let resolved = std::path::absolute(path);
    #[cfg(not(target_os = "windows"))]
    let resolved = path.canonicalize();
    resolved.ok().filter(|path| path.is_file())
}

fn start_writer(pending: &mut Pending) -> io::Result<()> {
    if !pending.writing {
        crate::background::spawn_named("write-desktop-recents", write_edits)?;
        pending.writing = true;
    }
    Ok(())
}

fn write_edits() {
    loop {
        let edit = lock(&PENDING).next_edit();
        match edit {
            Some(Edit::Register(files)) => {
                if let Err(error) = native::register(&files) {
                    crate::diagnostics::warn!("Could not update system recent documents: {error}");
                }
            }
            Some(Edit::Clear) => {
                if let Err(error) = native::clear() {
                    crate::diagnostics::warn!("Could not clear system recent documents: {error}");
                }
                lock(&PENDING).clearing = false;
                CLEAR_FINISHED.notify_all();
            }
            None => break,
        }
    }
}

impl Pending {
    fn next_batch(&mut self) -> Option<(u64, Vec<PathBuf>)> {
        if let Some(paths) = self.batches.pop_front() {
            return Some((self.revision, paths));
        }
        self.resolving = false;
        None
    }

    fn request_clear(&mut self) {
        // A slow lookup cannot hold up the desktop clear or repopulate the list.
        self.revision = self.revision.wrapping_add(1);
        self.batches.clear();
        self.resolved.clear();
        self.clear_requested = true;
    }

    fn accept_resolved(&mut self, revision: u64, files: Vec<PathBuf>) -> bool {
        if self.revision != revision || files.is_empty() {
            return false;
        }
        self.resolved.push_back(files);
        true
    }

    fn next_edit(&mut self) -> Option<Edit> {
        if std::mem::take(&mut self.clear_requested) {
            self.clearing = true;
            return Some(Edit::Clear);
        }
        if let Some(files) = self.resolved.pop_front() {
            return Some(Edit::Register(files));
        }
        self.writing = false;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_test_support::TempDir;

    #[test]
    fn desktop_recents_resolve_only_existing_files() -> io::Result<()> {
        let directory = TempDir::new("desktop-recents-resolution")?;
        let file = directory.path().join("recent.mkv");
        assert!(resolved_file(directory.path()).is_none());
        assert!(resolved_file(&file).is_none());
        std::fs::write(&file, b"fixture")?;
        #[cfg(target_os = "windows")]
        assert_eq!(resolved_file(&file), Some(file));
        #[cfg(not(target_os = "windows"))]
        assert_eq!(resolved_file(&file), Some(file.canonicalize()?));
        Ok(())
    }

    #[test]
    fn clearing_desktop_recents_retires_old_batches_and_precedes_new_registrations() {
        let mut pending = Pending::default();
        pending
            .batches
            .extend([vec!["resolving.mkv".into()], vec!["queued.mkv".into()]]);
        let (retired, resolving) = pending.next_batch().unwrap();
        assert_eq!(resolving, [PathBuf::from("resolving.mkv")]);
        assert!(pending.accept_resolved(retired, vec!["ready.mkv".into()]));

        pending.request_clear();
        assert!(pending.batches.is_empty());
        assert!(pending.resolved.is_empty());
        assert!(!pending.accept_resolved(retired, resolving));

        pending.batches.push_back(vec!["new.mkv".into()]);
        let (current, new) = pending.next_batch().unwrap();
        assert!(pending.accept_resolved(current, new));
        assert!(matches!(pending.next_edit(), Some(Edit::Clear)));
        assert!(pending.clearing);
        pending.clearing = false;
        assert!(matches!(pending.next_edit(), Some(Edit::Register(files))
            if files == [PathBuf::from("new.mkv")]));
        assert!(pending.next_edit().is_none());
    }
}
