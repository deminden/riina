use super::saved_filter_menu_shortcut;
use riina_core::video_filters;

/// Key aliases accepted by either the key-binding profile table or the saved
/// filter shortcut table, in upper, lower and mixed case.
pub(crate) const KEY_NAME_ALIASES: &[&str] = &[
    "SPACE",
    "space",
    "TAB",
    "tab",
    "LEFT",
    "LEFTARROW",
    "left",
    "RIGHT",
    "RIGHTARROW",
    "UP",
    "UPARROW",
    "DOWN",
    "DOWNARROW",
    "ENTER",
    "enter",
    "RETURN",
    "Return",
    "ESC",
    "esc",
    "ESCAPE",
    "Escape",
    "PGUP",
    "PAGEUP",
    "pageup",
    "PGDWN",
    "PAGEDOWN",
    "BS",
    "BACKSPACE",
    "DEL",
    "DELETE",
    "delete",
];

#[test]
fn saved_filter_key_aliases_keep_their_menu_shortcuts() {
    let recorded = |modifiers| {
        KEY_NAME_ALIASES
            .iter()
            .map(|alias| format!("{alias}={}", saved_filter_menu_shortcut(alias, modifiers)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(
        recorded(0),
        "SPACE=Space space=Space TAB=Tab tab=Tab LEFT=LeftArrow LEFTARROW=LeftArrow \
         left=LeftArrow RIGHT=RightArrow RIGHTARROW=RightArrow UP=UpArrow UPARROW=UpArrow \
         DOWN=DownArrow DOWNARROW=DownArrow ENTER=Return enter=Return RETURN=Return \
         Return=Return ESC=Escape esc=Escape ESCAPE=Escape Escape=Escape PGUP= PAGEUP= \
         pageup= PGDWN= PAGEDOWN= BS=Backspace BACKSPACE=Backspace DEL=Delete \
         DELETE=Delete delete=Delete"
    );
    // Slint shows the Shift modifier as a symbol in macOS menus.
    let shift = |expected: &str| {
        if crate::platform::capabilities().platform == riina_ui::PlatformKind::Macos {
            expected.replace("Shift+", "\u{21e7}")
        } else {
            expected.to_owned()
        }
    };
    assert_eq!(
        recorded(video_filters::SHORTCUT_SHIFT),
        shift(
            "SPACE=Shift+Space space=Shift+Space TAB=Shift+Tab tab=Shift+Tab \
         LEFT=Shift+LeftArrow LEFTARROW=Shift+LeftArrow left=Shift+LeftArrow \
         RIGHT=Shift+RightArrow RIGHTARROW=Shift+RightArrow UP=Shift+UpArrow \
         UPARROW=Shift+UpArrow DOWN=Shift+DownArrow DOWNARROW=Shift+DownArrow \
         ENTER=Shift+Return enter=Shift+Return RETURN=Shift+Return Return=Shift+Return \
         ESC=Shift+Escape esc=Shift+Escape ESCAPE=Shift+Escape Escape=Shift+Escape PGUP= \
         PAGEUP= pageup= PGDWN= PAGEDOWN= BS=Shift+Backspace BACKSPACE=Shift+Backspace \
         DEL=Shift+Delete DELETE=Shift+Delete delete=Shift+Delete"
        )
    );
}
