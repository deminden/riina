//! The Linux desktop's per-user recent files are shared with other applications.
mod bookmarks;

use bookmarks::Bookmarks;
use gtk::{
    gio,
    gio::prelude::{Cast, FileExt, FileExtManual, ObjectExt, SettingsExt as GioSettingsExt},
    glib,
    prelude::GtkSettingsExt,
};
use std::{
    cell::Cell,
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const APPLICATION: &std::ffi::CStr = c"Riina";
const BOOKMARKS_FILE: &str = "recently-used.xbel";
static GTK_RECORDING_ENABLED: AtomicBool = AtomicBool::new(true);

thread_local! {
    static OBSERVING_GTK_POLICY: Cell<bool> = const { Cell::new(false) };
}

pub(in crate::platform) fn register(files: &[PathBuf]) -> io::Result<()> {
    // The policy can change while paths resolve or the desktop writer is busy.
    if !GTK_RECORDING_ENABLED.load(Ordering::Relaxed) || !session_recording_enabled() {
        return Ok(());
    }
    let executable = std::env::current_exe()?;
    let argument = glib::shell_quote(&executable)
        .to_string_lossy()
        .replace('%', "%%");
    let command = std::ffi::CString::new(format!("{argument} %u")).map_err(io::Error::other)?;
    let path = location()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    update(&path, |bookmarks| {
        for path in files {
            let uri = gio::File::for_path(path).uri();
            let (content, _) = gio::content_type_guess(Some(path), None);
            let mime = gio::content_type_get_mime_type(&content);
            let mime = mime.as_ref().map_or(c"application/octet-stream", |mime| {
                mime.as_gstr().to_cstr_until_nul()
            });
            bookmarks.register(
                uri.as_gstr().to_cstr_until_nul(),
                mime,
                APPLICATION,
                &command,
            );
        }
        true
    })
}

pub(in crate::platform) fn observe_gtk_recording_policy() -> bool {
    if gtk::is_initialized_main_thread()
        && !OBSERVING_GTK_POLICY.get()
        && let Some(settings) = gtk::Settings::default()
    {
        GTK_RECORDING_ENABLED.store(settings.is_gtk_recent_files_enabled(), Ordering::Relaxed);
        settings.connect_gtk_recent_files_enabled_notify(|settings| {
            GTK_RECORDING_ENABLED.store(settings.is_gtk_recent_files_enabled(), Ordering::Relaxed);
        });
        OBSERVING_GTK_POLICY.set(true);
    }
    GTK_RECORDING_ENABLED.load(Ordering::Relaxed)
}

fn session_recording_enabled() -> bool {
    // The Slint player can run without initializing a GTK widget. Read the
    // system privacy setting directly when the GNOME schema is available.
    const REMEMBER: &str = "remember-recent-files";
    gio::SettingsSchemaSource::default()
        .and_then(|source| source.lookup("org.gnome.desktop.privacy", true))
        .filter(|schema| schema.has_key(REMEMBER))
        .is_none_or(|schema| {
            let backend = privacy_settings_backend();
            gio::Settings::new_full(&schema, Some(&backend), None).boolean(REMEMBER)
        })
}

fn privacy_settings_backend() -> gio::SettingsBackend {
    let backend = gio::SettingsBackend::default();
    let backend_type = backend.type_();
    let keyfile_selected =
        gio::IOExtensionPoint::lookup(gio::SETTINGS_BACKEND_EXTENSION_POINT_NAME)
            .and_then(|point| point.extension_by_name("keyfile"))
            .is_some_and(|extension| extension.type_() == backend_type);
    if keyfile_selected {
        // The shared keyfile backend updates its cache through GLib file monitor
        // callbacks. A fresh instance reads the current values and system locks.
        return glib::Object::with_type(backend_type)
            .downcast::<gio::SettingsBackend>()
            .unwrap_or(backend);
    }
    backend
}

pub(in crate::platform) fn clear() -> io::Result<()> {
    update(&location()?, |bookmarks| {
        bookmarks.remove_application(APPLICATION)
    })
}

fn location() -> io::Result<PathBuf> {
    dirs::data_local_dir()
        .map(|path| path.join(BOOKMARKS_FILE))
        .ok_or_else(|| io::Error::other("The user data directory is unavailable"))
}

fn update(path: &Path, edit: impl Fn(&mut Bookmarks) -> bool) -> io::Result<()> {
    let file = gio::File::for_path(path);
    for _ in 0..4 {
        let mut bookmarks = Bookmarks::new()?;
        let etag = match file.load_contents(gio::Cancellable::NONE) {
            Ok((data, etag)) => {
                bookmarks.load(&data)?;
                Some(etag.ok_or_else(|| {
                    io::Error::other("The desktop recent-file version is unavailable")
                })?)
            }
            Err(error) if error.matches(gio::IOErrorEnum::NotFound) => None,
            Err(error) => return Err(io::Error::other(error)),
        };
        if !edit(&mut bookmarks) {
            return Ok(());
        }
        let bytes = bookmarks.to_bytes()?;
        if let Some(etag) = etag {
            match file.replace_contents(
                &bytes,
                Some(&etag),
                false,
                gio::FileCreateFlags::PRIVATE,
                gio::Cancellable::NONE,
            ) {
                Ok(_) => return Ok(()),
                Err(error) if error.matches(gio::IOErrorEnum::WrongEtag) => continue,
                Err(error) => return Err(io::Error::other(error)),
            }
        }
        match super::super::settings_file::save_new(path, &bytes) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other(
        "The desktop recent-file list kept changing",
    ))
}

#[cfg(test)]
mod tests;
