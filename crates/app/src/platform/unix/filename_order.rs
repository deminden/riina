//! Use the desktop locale for filename ordering on discovery workers.

use gtk::glib::FilenameCollationKey;
use std::{cmp::Ordering, ffi::CStr, ptr};

thread_local! {
    static FILENAME_LOCALE: Option<FilenameLocale> =
        FilenameLocale::new(c"").or_else(|| FilenameLocale::new(c"C"));
}

pub fn natural_compare(left: &str, right: &str) -> Ordering {
    FILENAME_LOCALE
        .with(|locale| {
            locale
                .as_ref()
                .and_then(|locale| locale.compare(left, right))
        })
        .unwrap_or_else(|| left.cmp(right))
}

struct FilenameLocale(libc::locale_t);

impl FilenameLocale {
    fn new(name: &CStr) -> Option<Self> {
        // SAFETY: name is NUL-terminated and the null base requests a new locale.
        // Use the locale encoding as well as its ordering when GLib builds a key.
        let locale = unsafe {
            libc::newlocale(
                libc::LC_COLLATE_MASK | libc::LC_CTYPE_MASK,
                name.as_ptr(),
                ptr::null_mut(),
            )
        };
        if locale.is_null() {
            None
        } else {
            Some(Self(locale))
        }
    }

    fn compare(&self, left: &str, right: &str) -> Option<Ordering> {
        // SAFETY: self owns a live locale through the comparison and restoration.
        let previous = unsafe { libc::uselocale(self.0) };
        if previous.is_null() {
            return None;
        }
        let _restore = RestoreLocale(previous);
        Some(FilenameCollationKey::from(left).cmp(&FilenameCollationKey::from(right)))
    }
}

impl Drop for FilenameLocale {
    fn drop(&mut self) {
        // SAFETY: this is our owned locale and comparisons have restored their
        // caller's locale before this value is released.
        unsafe { libc::freelocale(self.0) };
    }
}

struct RestoreLocale(libc::locale_t);

impl Drop for RestoreLocale {
    fn drop(&mut self) {
        // SAFETY: uselocale returned this locale on the current thread. Neither
        // of the GLib key calls changes the thread's locale or frees it.
        unsafe { libc::uselocale(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_order_uses_numeric_runs_without_overflow() {
        for (left, right) in [
            ("clip2.mkv", "clip10.mkv"),
            ("clip0002a.mkv", "clip2b.mkv"),
            (
                "clip999999999999999999999999999999",
                "clip1000000000000000000000000000000",
            ),
            ("音楽2.wav", "音楽10.wav"),
        ] {
            assert_eq!(natural_compare(left, right), Ordering::Less);
            assert_eq!(natural_compare(right, left), Ordering::Greater);
        }
        assert_eq!(natural_compare("", ""), Ordering::Equal);
    }

    #[test]
    fn filename_comparison_restores_the_thread_locale() {
        // SAFETY: a null argument queries the current locale without changing it.
        let before = unsafe { libc::uselocale(ptr::null_mut()) };
        assert_eq!(
            natural_compare("épisode2.mkv", "e\u{301}pisode2.mkv"),
            Ordering::Equal
        );
        // SAFETY: this is another query on the same thread.
        let after = unsafe { libc::uselocale(ptr::null_mut()) };
        assert_eq!(before, after);
    }
}
