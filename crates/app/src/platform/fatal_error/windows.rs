//! A Win32 message box, available before any Slint window exists.

pub(crate) fn show_fatal_error(title: &str, text: &str) {
    use ::windows::{
        Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
        core::PCWSTR,
    };
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let text: Vec<u16> = text
        .replace('\0', "�")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    // SAFETY: both UTF-16 strings are terminated and owned until the dialog returns.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}
