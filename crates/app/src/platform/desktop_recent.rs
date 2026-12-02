//! Resolve desktop recent-file entries away from the player event loop.
#[cfg(target_os = "linux")]
use super::unix::recent_documents as native;
#[cfg(target_os = "windows")]
use super::windows::recent_documents as native;
use riina_core::sync::lock;
use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
    sync::Mutex,
};

static RECENTS: Registrations = Registrations {
    pending: Mutex::new(Pending {
        batches: VecDeque::new(),
        revision: 0,
        running: false,
    }),
    native_write: Mutex::new(()),
};

#[derive(Default)]
struct Pending {
    batches: VecDeque<Vec<PathBuf>>,
    revision: u64,
    running: bool,
}

#[derive(Default)]
struct Registrations {
    pending: Mutex<Pending>,
    native_write: Mutex<()>,
}

pub(super) fn remember(paths: impl Iterator<Item = PathBuf>) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    if !native::recording_enabled() {
        return Ok(());
    }

    let paths = paths.collect::<Vec<_>>();
    if paths.is_empty() {
        return Ok(());
    }

    let mut pending = lock(&RECENTS.pending);
    pending.batches.push_back(paths);
    if !pending.running {
        if let Err(error) = crate::background::spawn_named("desktop-recent-files", drain) {
            pending.batches.clear();
            return Err(error);
        }
        pending.running = true;
    }
    Ok(())
}

pub(super) fn clear() -> io::Result<()> {
    RECENTS.clear(native::clear)
}

fn drain() {
    while let Some((revision, paths)) = RECENTS.next() {
        let files = paths
            .iter()
            .take_while(|_| RECENTS.is_current(revision))
            .filter_map(|path| resolved_file(path))
            .collect::<Vec<_>>();
        if !files.is_empty()
            && let Err(error) = RECENTS.publish(revision, || native::register(&files))
        {
            crate::diagnostics::warn!("Could not update system recent documents: {error}");
        }
    }
}

fn resolved_file(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok().filter(|path| path.is_file())
}

impl Registrations {
    fn next(&self) -> Option<(u64, Vec<PathBuf>)> {
        let mut pending = lock(&self.pending);
        if let Some(paths) = pending.batches.pop_front() {
            return Some((pending.revision, paths));
        }
        pending.running = false;
        None
    }

    fn is_current(&self, revision: u64) -> bool {
        lock(&self.pending).revision == revision
    }

    fn publish(&self, revision: u64, register: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        let _write = lock(&self.native_write);
        if self.is_current(revision) {
            register()?;
        }
        Ok(())
    }

    fn clear(&self, clear_native: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        // Retire requests before the desktop clear. A network lookup in progress
        // does not hold this write lock and its result cannot repopulate the list.
        let _write = lock(&self.native_write);
        {
            let mut pending = lock(&self.pending);
            pending.revision = pending.revision.wrapping_add(1);
            pending.batches.clear();
        }
        clear_native()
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
        assert_eq!(resolved_file(&file), Some(file.canonicalize()?));
        Ok(())
    }

    #[test]
    fn clearing_desktop_recents_retires_pending_and_in_flight_paths() {
        let recents = Registrations::default();
        lock(&recents.pending)
            .batches
            .extend([vec!["resolving.mkv".into()], vec!["queued.mkv".into()]]);
        let (retired, resolving) = recents.next().unwrap();
        assert_eq!(resolving, [PathBuf::from("resolving.mkv")]);

        recents.clear(|| Ok(())).unwrap();
        lock(&recents.pending)
            .batches
            .push_back(vec!["new.mkv".into()]);
        let (current, new) = recents.next().unwrap();
        assert_eq!(new, [PathBuf::from("new.mkv")]);
        assert!(recents.next().is_none());
        recents
            .publish(retired, || panic!("a retired lookup tried to register"))
            .unwrap();
        let mut published = false;
        recents
            .publish(current, || {
                published = true;
                Ok(())
            })
            .unwrap();
        assert!(published);
    }
}
