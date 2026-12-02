//! Use AppKit's recent documents and preserve the optional signature-change backup.
use objc2::{
    MainThreadMarker,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_app_kit::NSDocumentController;
use objc2_foundation::{
    NSArray, NSData, NSNumber, NSString, NSURL, NSURLBookmarkCreationOptions,
    NSURLBookmarkResolutionOptions, NSURLIsDirectoryKey, NSURLPathKey, NSUserDefaults,
};
use riina_core::RecentMedia;

fn workaround_enabled(defaults: &NSUserDefaults) -> bool {
    defaults.boolForKey(objc2_foundation::ns_string!(
        "enableRecentDocumentsWorkaround"
    ))
}

fn backup_key() -> &'static NSString {
    objc2_foundation::ns_string!("recentDocumentBookmarks")
}

pub(in crate::platform) fn remember<'a>(
    references: impl IntoIterator<Item = &'a str>,
) -> std::io::Result<()> {
    let main = MainThreadMarker::new().ok_or_else(|| {
        std::io::Error::other("Recent documents must be updated on the macOS main thread")
    })?;
    let controller = NSDocumentController::sharedDocumentController(main);
    if controller.maximumRecentDocumentCount() == 0 {
        return Ok(());
    }
    let mut changed = false;
    for url in references.into_iter().filter_map(document_url) {
        controller.noteNewRecentDocumentURL(&url);
        changed = true;
    }
    let defaults = NSUserDefaults::standardUserDefaults();
    if changed && workaround_enabled(&defaults) {
        save(&controller.recentDocumentURLs(), &defaults);
    }
    Ok(())
}

fn document_url(reference: &str) -> Option<Retained<NSURL>> {
    if let Some(path) = crate::file_actions::local_media_path(reference) {
        // Register the selected path so links keep their own names in Open Recent.
        let path = std::path::absolute(path).ok()?;
        let kind = path.metadata().ok()?.file_type();
        if !kind.is_dir() && !kind.is_file() {
            return None;
        }
        let path = NSString::from_str(path.to_str()?);
        return Some(NSURL::fileURLWithPath_isDirectory(&path, kind.is_dir()));
    }
    let address = riina_core::stream_address::explicit_stream_url(reference)?;
    NSURL::URLWithString(&NSString::from_str(&address))
}

pub(in crate::platform) fn clear() -> std::io::Result<()> {
    let main = MainThreadMarker::new().ok_or_else(|| {
        std::io::Error::other("Recent documents must be cleared on the macOS main thread")
    })?;
    NSUserDefaults::standardUserDefaults().removeObjectForKey(backup_key());
    // SAFETY: AppKit accepts a nil sender for a programmatic clear on the main thread.
    unsafe { NSDocumentController::sharedDocumentController(main).clearRecentDocuments(None) };
    Ok(())
}

pub(in crate::platform) fn restore(main: MainThreadMarker) {
    let defaults = NSUserDefaults::standardUserDefaults();
    if !workaround_enabled(&defaults) {
        return;
    }
    let controller = NSDocumentController::sharedDocumentController(main);
    let limit = controller.maximumRecentDocumentCount();
    if limit == 0 {
        return;
    }
    let backup = defaults.arrayForKey(backup_key());
    let current = controller.recentDocumentURLs();
    if !current.is_empty() {
        if backup.is_none() {
            save(&current, &defaults);
        }
        return;
    }
    let Some(backup) = backup else {
        return;
    };
    let keys = bookmark_keys();
    let mut entries = backup.to_vec();
    let mut urls = Vec::new();
    let mut refreshed = false;
    for entry in &mut entries {
        if urls.len() == limit {
            break;
        }
        let Some(document) = restore_url(entry, &keys) else {
            continue;
        };
        // Keep unresolved bookmarks so they can be recovered when the volume returns.
        if document.stale
            && let Some(data) = file_bookmark(&document.url, &keys)
        {
            *entry = data.into();
            refreshed = true;
        }
        urls.push(document.url);
    }
    // AppKit gives each added document first place in the recent list.
    for url in urls.iter().rev() {
        controller.noteNewRecentDocumentURL(url);
    }
    if refreshed {
        write_backup(&entries, &defaults);
    }
}

pub(in crate::platform) fn snapshot(main: MainThreadMarker) -> Vec<RecentMedia> {
    let controller = NSDocumentController::sharedDocumentController(main);
    let limit = controller.maximumRecentDocumentCount();
    if limit == 0 {
        return Vec::new();
    }
    controller
        .recentDocumentURLs()
        .iter()
        .take(limit)
        .filter_map(|url| media(&url))
        .collect()
}

fn media(url: &NSURL) -> Option<RecentMedia> {
    let path = url.absoluteString()?.to_string();
    let title = url
        .lastPathComponent()
        .map_or_else(|| path.clone(), |name| name.to_string());
    Some(RecentMedia {
        path,
        title,
        position: 0.0,
    })
}

fn save(urls: &NSArray<NSURL>, defaults: &NSUserDefaults) {
    if urls.is_empty() {
        return;
    }
    let keys = bookmark_keys();
    let bookmarks: Vec<Retained<AnyObject>> = urls
        .iter()
        .filter_map(|url| {
            file_bookmark(&url, &keys)
                .map(Into::into)
                .or_else(|| url.absoluteString().map(Into::into))
        })
        .collect();
    write_backup(&bookmarks, defaults);
}

fn file_bookmark(url: &NSURL, keys: &NSArray<NSString>) -> Option<Retained<NSData>> {
    if !url.isFileURL() {
        return None;
    }
    url.bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
        NSURLBookmarkCreationOptions::WithoutImplicitSecurityScope,
        Some(keys),
        None,
    )
    .ok()
}

fn write_backup(entries: &[Retained<AnyObject>], defaults: &NSUserDefaults) {
    let bookmarks = NSArray::from_retained_slice(entries);
    // SAFETY: the entries are property-list values from defaults or new bookmarks and URLs.
    unsafe { defaults.setObject_forKey(Some(&bookmarks), backup_key()) };
}

struct RestoredDocument {
    url: Retained<NSURL>,
    stale: bool,
}

fn restore_url(value: &AnyObject, keys: &NSArray<NSString>) -> Option<RestoredDocument> {
    let document = if let Some(bookmark) = value.downcast_ref::<NSData>() {
        resolve_bookmark(bookmark, keys)?
    } else {
        RestoredDocument {
            url: NSURL::URLWithString(value.downcast_ref::<NSString>()?)?,
            stale: false,
        }
    };
    let supported = document.url.isFileURL()
        || document.url.absoluteString().is_some_and(|address| {
            riina_core::stream_address::explicit_stream_url(&address.to_string()).is_some()
        });
    supported.then_some(document)
}

fn resolve_bookmark(data: &NSData, keys: &NSArray<NSString>) -> Option<RestoredDocument> {
    let mut stale = Bool::NO;
    // SAFETY: the bookmark and writable freshness flag are valid for the call.
    let result = unsafe {
        NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
            data,
            NSURLBookmarkResolutionOptions::WithoutUI
                | NSURLBookmarkResolutionOptions::WithoutMounting
                | NSURLBookmarkResolutionOptions::WithoutImplicitStartAccessing,
            None,
            &raw mut stale,
        )
    };
    match result {
        Ok(url) => Some(RestoredDocument {
            url,
            stale: stale.as_bool(),
        }),
        Err(_) => Some(RestoredDocument {
            url: last_known_file_url(data, keys)?,
            stale: false,
        }),
    }
}

fn last_known_file_url(data: &NSData, keys: &NSArray<NSString>) -> Option<Retained<NSURL>> {
    let values = NSURL::resourceValuesForKeys_fromBookmarkData(keys, data)?;
    // SAFETY: Foundation exports both keys as immutable strings.
    let (path_key, directory_key) = unsafe { (NSURLPathKey, NSURLIsDirectoryKey) };
    let path = values.objectForKey(path_key)?.downcast::<NSString>().ok()?;
    let is_directory = values
        .objectForKey(directory_key)
        .and_then(|value| value.downcast::<NSNumber>().ok())
        .is_some_and(|value| value.boolValue());
    Some(NSURL::fileURLWithPath_isDirectory(&path, is_directory))
}

fn bookmark_keys() -> Retained<NSArray<NSString>> {
    // SAFETY: Foundation exports both keys as immutable strings.
    NSArray::from_slice(&unsafe { [NSURLPathKey, NSURLIsDirectoryKey] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io, os::unix::fs::symlink};

    #[test]
    fn recent_document_keeps_selected_link_name_and_file_url_identity() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let target = directory.path().join("Original.avi");
        std::fs::write(&target, b"")?;
        let link = directory.path().join("Selected #% clip.avi");
        symlink(&target, &link)?;

        let to_url = |reference| {
            document_url(reference)
                .ok_or_else(|| io::Error::other("Expected a recent document URL"))
        };
        let url = to_url(
            link.to_str()
                .ok_or_else(|| io::Error::other("Expected UTF-8 test path"))?,
        )?;
        let entry = media(&url).ok_or_else(|| io::Error::other("Expected a recent document"))?;
        assert_eq!(entry.title, "Selected #% clip.avi");
        assert!(entry.path.ends_with("Selected%20%23%25%20clip.avi"));
        assert_eq!(to_url(&entry.path)?.absoluteString(), url.absoluteString());
        Ok(())
    }

    #[test]
    fn bookmark_fallback_keeps_the_escaped_directory_url() -> io::Result<()> {
        let temporary = tempfile::tempdir()?;
        let root = temporary.path().canonicalize()?;
        let folder = root.join("Folder #%");
        std::fs::create_dir(&folder)?;
        let reference = folder
            .to_str()
            .ok_or_else(|| io::Error::other("Expected a UTF-8 test path"))?;
        let url = document_url(reference)
            .ok_or_else(|| io::Error::other("Expected a recent folder URL"))?;
        let keys = bookmark_keys();
        let data = file_bookmark(&url, &keys)
            .ok_or_else(|| io::Error::other("Expected a recent folder bookmark"))?;
        std::fs::remove_dir(&folder)?;
        let fallback = last_known_file_url(&data, &keys)
            .and_then(|url| url.absoluteString())
            .ok_or_else(|| io::Error::other("Expected the bookmark's last known folder URL"))?;
        assert!(fallback.to_string().ends_with("Folder%20%23%25/"));
        Ok(())
    }
}
