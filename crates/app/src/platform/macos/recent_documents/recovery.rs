//! Resolve optional launch bookmarks off the AppKit thread before updating its list.
use super::{
    RestoredDocument, backup_key, bookmark_keys, file_bookmark, resolve_bookmark,
    workaround_enabled, write_backup,
};
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_app_kit::NSDocumentController;
use objc2_foundation::{NSArray, NSData, NSString, NSURL, NSUserDefaults};
use std::cell::Cell;

thread_local! {
    static REVISION: Cell<u64> = const { Cell::new(0) };
}

enum Bookmark {
    File(Vec<u8>),
    Address(String),
}

enum Work {
    BackUp(Vec<Retained<NSURL>>),
    Restore(Vec<Bookmark>, usize),
}

enum Update {
    Backup(Vec<Retained<NSURL>>, Vec<Bookmark>),
    Restored(Vec<Retained<NSURL>>, Option<Vec<Bookmark>>),
}

pub(super) fn retire() {
    REVISION.with(|revision| revision.set(revision.get().wrapping_add(1)));
}

pub(in crate::platform) fn restore(
    main: MainThreadMarker,
    can_publish: impl FnOnce() -> bool + 'static,
    published: impl FnOnce(MainThreadMarker) + 'static,
) {
    let defaults = NSUserDefaults::standardUserDefaults();
    let controller = NSDocumentController::sharedDocumentController(main);
    let limit = controller.maximumRecentDocumentCount();
    if limit == 0 || !workaround_enabled(&defaults) {
        return;
    }
    let current = controller.recentDocumentURLs();
    let backup = defaults.arrayForKey(backup_key());
    let work = match (current.is_empty(), backup) {
        (false, None) => Work::BackUp(current.to_vec()),
        (true, Some(backup)) => Work::Restore(
            backup
                .iter()
                .filter_map(|entry| Bookmark::read(&entry))
                .collect(),
            limit,
        ),
        _ => return,
    };
    retire();
    let revision = REVISION.with(Cell::get);
    let (send, response) = tokio::sync::oneshot::channel();
    if let Err(error) = crate::background::spawn_named("macos-recent-bookmarks", move || {
        let update = autoreleasepool(|_| work.resolve());
        // The requester may have stopped waiting; the reply then has no recipient.
        let _ = send.send(update);
    }) {
        crate::diagnostics::warn!("Could not start recent-document recovery: {error}");
        return;
    }
    if let Err(error) = slint::spawn_local(async move {
        if let Ok(update) = response.await
            && let Some(main) = MainThreadMarker::new()
            && REVISION.with(Cell::get) == revision
            && can_publish()
            && update.apply(main)
        {
            published(main);
        }
    }) {
        crate::diagnostics::warn!("Could not schedule recent-document recovery: {error}");
    }
}

impl Work {
    fn resolve(self) -> Update {
        let keys = bookmark_keys();
        match self {
            Self::BackUp(urls) => {
                let entries = urls
                    .iter()
                    .filter_map(|url| Bookmark::from_url(url, &keys))
                    .collect();
                Update::Backup(urls, entries)
            }
            Self::Restore(mut entries, limit) => {
                let mut urls = Vec::new();
                let mut refreshed = false;
                for entry in &mut entries {
                    if urls.len() == limit {
                        break;
                    }
                    let Some(document) = entry.resolve(&keys) else {
                        continue;
                    };
                    // Keep unresolved bookmarks for volumes that can return later.
                    if document.stale
                        && let Some(data) = file_bookmark(&document.url, &keys)
                    {
                        *entry = Bookmark::File(data.to_vec());
                        refreshed = true;
                    }
                    urls.push(document.url);
                }
                Update::Restored(urls, refreshed.then_some(entries))
            }
        }
    }
}

impl Update {
    fn apply(self, main: MainThreadMarker) -> bool {
        let defaults = NSUserDefaults::standardUserDefaults();
        let controller = NSDocumentController::sharedDocumentController(main);
        let limit = controller.maximumRecentDocumentCount();
        if limit == 0 || !workaround_enabled(&defaults) {
            return false;
        }
        let current = controller.recentDocumentURLs();
        match self {
            Self::Backup(original, entries)
                if defaults.arrayForKey(backup_key()).is_none()
                    && current.len() == original.len()
                    && current
                        .iter()
                        .zip(&original)
                        .all(|(left, right)| left.absoluteString() == right.absoluteString()) =>
            {
                save(&entries, &defaults)
            }
            Self::Restored(mut urls, entries) if current.is_empty() => {
                urls.truncate(limit);
                // Each added document goes to the front of AppKit's list.
                for url in urls.iter().rev() {
                    controller.noteNewRecentDocumentURL(url);
                }
                if let Some(entries) = entries {
                    save(&entries, &defaults);
                }
                return !urls.is_empty();
            }
            _ => {}
        }
        false
    }
}

impl Bookmark {
    fn read(value: &AnyObject) -> Option<Self> {
        if let Some(data) = value.downcast_ref::<NSData>() {
            Some(Self::File(data.to_vec()))
        } else {
            Some(Self::Address(value.downcast_ref::<NSString>()?.to_string()))
        }
    }

    fn from_url(url: &NSURL, keys: &NSArray<NSString>) -> Option<Self> {
        if let Some(data) = file_bookmark(url, keys) {
            Some(Self::File(data.to_vec()))
        } else {
            Some(Self::Address(url.absoluteString()?.to_string()))
        }
    }

    fn resolve(&self, keys: &NSArray<NSString>) -> Option<RestoredDocument> {
        let document = match self {
            Self::File(bytes) => resolve_bookmark(&NSData::with_bytes(bytes), keys)?,
            Self::Address(address) => RestoredDocument {
                url: NSURL::URLWithString(&NSString::from_str(address))?,
                stale: false,
            },
        };
        let supported = document.url.isFileURL()
            || document.url.absoluteString().is_some_and(|address| {
                riina_core::stream_address::explicit_stream_url(&address.to_string()).is_some()
            });
        supported.then_some(document)
    }
}

fn save(entries: &[Bookmark], defaults: &NSUserDefaults) {
    let values = entries
        .iter()
        .map(|entry| match entry {
            Bookmark::File(data) => NSData::with_bytes(data).into(),
            Bookmark::Address(address) => NSString::from_str(address).into(),
        })
        .collect::<Vec<_>>();
    write_backup(&values, defaults);
}
