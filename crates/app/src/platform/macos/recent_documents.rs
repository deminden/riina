//! Use AppKit's recent documents and preserve the optional signature-change backup.
use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::NSDocumentController;
use objc2_foundation::{
    NSArray, NSData, NSObject, NSString, NSURL, NSURLBookmarkCreationOptions,
    NSURLBookmarkResolutionOptions, NSURLPathKey, NSUserDefaults,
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
        let path = path.canonicalize().ok()?;
        let directory = path.is_dir();
        return (directory || path.is_file()).then(|| {
            let path = NSString::from_str(&path.to_string_lossy());
            NSURL::fileURLWithPath_isDirectory(&path, directory)
        });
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
    let urls = backup
        .iter()
        .filter_map(restore_url)
        .take(limit)
        .collect::<Vec<_>>();
    // AppKit gives each added document first place in the recent list.
    for url in urls.iter().rev() {
        controller.noteNewRecentDocumentURL(url);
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
    let keys = path_keys();
    let bookmarks: Vec<Retained<NSObject>> = urls
        .iter()
        .filter_map(|url| {
            if url.isFileURL()
                && let Ok(bookmark) = url
                    .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
                        NSURLBookmarkCreationOptions::WithoutImplicitSecurityScope,
                        Some(&keys),
                        None,
                    )
            {
                return Some(Retained::into_super(bookmark));
            }
            url.absoluteString().map(Retained::into_super)
        })
        .collect();
    let bookmarks = NSArray::from_retained_slice(&bookmarks);
    // SAFETY: the array contains immutable property-list data and strings.
    unsafe { defaults.setObject_forKey(Some(&bookmarks), backup_key()) };
}

fn restore_url(value: Retained<AnyObject>) -> Option<Retained<NSURL>> {
    match value.downcast::<NSData>() {
        Ok(bookmark) => resolve_bookmark(&bookmark),
        Err(value) => {
            let url = value.downcast::<NSString>().ok()?;
            NSURL::URLWithString(&url)
        }
    }
    .filter(|url| {
        url.isFileURL()
            || url.absoluteString().is_some_and(|address| {
                riina_core::stream_address::explicit_stream_url(&address.to_string()).is_some()
            })
    })
}

fn resolve_bookmark(data: &NSData) -> Option<Retained<NSURL>> {
    // SAFETY: the bookmark is retained for the call. A null stale pointer is supported.
    let result = unsafe {
        NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
            data,
            NSURLBookmarkResolutionOptions::WithoutUI
                | NSURLBookmarkResolutionOptions::WithoutMounting
                | NSURLBookmarkResolutionOptions::WithoutImplicitStartAccessing,
            None,
            std::ptr::null_mut(),
        )
    };
    result.ok().or_else(|| {
        let keys = path_keys();
        let values = NSURL::resourceValuesForKeys_fromBookmarkData(&keys, data)?;
        // SAFETY: NSURLPathKey is an immutable system constant.
        let path = values
            .objectForKey(unsafe { NSURLPathKey })?
            .downcast::<NSString>()
            .ok()?;
        Some(NSURL::fileURLWithPath_isDirectory(&path, false))
    })
}

fn path_keys() -> Retained<NSArray<NSString>> {
    // SAFETY: NSURLPathKey is an immutable system constant.
    NSArray::from_slice(&[unsafe { NSURLPathKey }])
}
