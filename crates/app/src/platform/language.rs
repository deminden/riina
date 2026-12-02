//! System locale services; metadata formatting stays outside the playback core.

pub(crate) mod history_time;
mod names;
mod track_labels;
pub(crate) use names::{LanguageNames, track_menu_title};
pub(crate) use track_labels::TrackLabels;

pub(crate) fn search_locale_identifier() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        ["LC_ALL", "LC_CTYPE", "LANG"]
            .into_iter()
            .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()))
    }
    #[cfg(not(target_os = "linux"))]
    {
        numeric_locale_identifier()
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn current_locale_identifier() -> Option<String> {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    // LOCALE_NAME_MAX_LENGTH from the Windows SDK, including the terminator.
    let mut name = [0_u16; 85];
    // SAFETY: the SDK bound includes the terminator. The wrapper borrows the complete
    // writable array for the call; decode only the reported initialized prefix.
    let length = unsafe { GetUserDefaultLocaleName(&mut name) };
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    String::from_utf16(name.get(..length)?).ok()
}

#[cfg(target_os = "linux")]
pub(crate) fn current_locale_identifier() -> Option<String> {
    sys_locale::get_locale()
}

#[cfg(target_os = "windows")]
pub(crate) fn numeric_locale_identifier() -> Option<String> {
    current_locale_identifier()
}

#[cfg(target_os = "linux")]
pub(crate) fn numeric_locale_identifier() -> Option<String> {
    ["LC_ALL", "LC_NUMERIC", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()))
        .map(normalize_region_identifier)
}

#[cfg(target_os = "macos")]
pub(crate) fn numeric_locale_identifier() -> Option<String> {
    use objc2_foundation::NSLocale;
    let identifier =
        objc2::rc::autoreleasepool(|_| NSLocale::currentLocale().localeIdentifier().to_string());
    Some(normalize_region_identifier(identifier))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn normalize_region_identifier(identifier: String) -> String {
    let region = identifier.split(['.', '@']).next().unwrap_or(&identifier);
    region.replace('_', "-")
}

#[cfg(target_os = "macos")]
pub(crate) fn current_locale_identifier() -> Option<String> {
    sys_locale::get_locale()
}

#[cfg(target_os = "macos")]
pub(crate) fn language_name(identifier: &str) -> Option<String> {
    use objc2_foundation::{NSLocale, NSString};
    objc2::rc::autoreleasepool(|_| {
        let name = NSLocale::currentLocale()
            .localizedStringForLocaleIdentifier(&NSString::from_str(identifier))
            .to_string();
        // Foundation returns a non-null retained string; keep empty output as
        // the caller's signal to fall back to its portable locale formatter.
        (!name.is_empty()).then_some(name)
    })
}
