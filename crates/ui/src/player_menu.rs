//! Reuse the generated player's live menu and shortcuts in a bounded presenter.
use crate::{
    PlayerWindow,
    menu_tree::{MenuFromItemTree, capture_bar},
};
use slint_runtime::{
    Keys, ModelRc, PlatformError, SharedString, VecModel,
    platform::Key,
    private_unstable_api::re_exports::{Menu, MenuEntry, SharedVector},
};

pub struct PlayerMenuCatalog(MenuFromItemTree);

pub struct PlayerMenuItem {
    pub id: SharedString,
    pub title: SharedString,
    pub shortcut: String,
    pub separator: bool,
    pub enabled: bool,
    pub checkable: bool,
    pub checked: bool,
    pub children: Vec<Self>,
}

impl PlayerMenuCatalog {
    pub fn new_player() -> Result<(PlayerWindow, Self), PlatformError> {
        let (component, tree) = capture_bar(PlayerWindow::new)?;
        component.set_native_video(false);
        // The open overlay keeps one generation even while the shortcut menu
        // refreshes its own entries as focus and modifiers change.
        let source = Self(MenuFromItemTree::new(tree));
        let labels = source
            .entries(None)
            .iter()
            .map(|entry| entry.title.clone())
            .collect::<Vec<_>>();
        component.set_player_menu_labels(ModelRc::new(VecModel::from(labels)));
        Ok((component, source))
    }

    pub fn items(&self) -> Vec<PlayerMenuItem> {
        self.items_under(None)
    }

    pub fn items_in_family(&self, family: usize) -> Vec<PlayerMenuItem> {
        self.entries(None)
            .get(family)
            .map_or_else(Vec::new, |entry| self.items_under(Some(entry)))
    }

    pub fn activate(&self, id: SharedString) {
        self.0.activate(&MenuEntry {
            id,
            ..Default::default()
        });
    }

    fn entries(&self, parent: Option<&MenuEntry>) -> SharedVector<MenuEntry> {
        let mut entries = SharedVector::default();
        self.0.sub_menu(parent, &mut entries);
        entries
    }

    fn items_under(&self, parent: Option<&MenuEntry>) -> Vec<PlayerMenuItem> {
        self.entries(parent)
            .iter()
            .map(|entry| PlayerMenuItem {
                id: entry.id.clone(),
                title: entry.title.clone(),
                shortcut: shortcut_caption(&entry.shortcut),
                separator: entry.is_separator,
                enabled: entry.enabled,
                checkable: entry.checkable,
                checked: entry.checked,
                children: if entry.has_sub_menu {
                    self.items_under(Some(entry))
                } else {
                    Vec::new()
                },
            })
            .collect()
    }
}

fn shortcut_caption(shortcut: &Keys) -> String {
    // Slint's serialized parts include matching rules and non-printing key codes.
    shortcut
        .to_parts()
        .filter_map(|part| match part {
            "Shift?" | "Alt?" => None,
            "Control" => Some("Ctrl".into()),
            "Meta" => Some("Super".into()),
            "Alt" | "Shift" => Some(part.into()),
            key => Some(key_caption(key)),
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn key_caption(text: &str) -> String {
    let mut chars = text.chars();
    let Some(key) = chars.next() else {
        return String::new();
    };
    if chars.next().is_some() {
        return text.to_owned();
    }
    let first = char::from(Key::F1);
    if (first..=char::from(Key::F24)).contains(&key) {
        return format!("F{}", u32::from(key) - u32::from(first) + 1);
    }
    [
        (Key::Space, "Space"),
        (Key::Return, "Enter"),
        (Key::Escape, "Esc"),
        (Key::Tab, "Tab"),
        (Key::Backtab, "Shift+Tab"),
        (Key::Backspace, "Backspace"),
        (Key::Delete, "Delete"),
        (Key::Insert, "Insert"),
        (Key::Home, "Home"),
        (Key::End, "End"),
        (Key::PageUp, "Page Up"),
        (Key::PageDown, "Page Down"),
        (Key::LeftArrow, "←"),
        (Key::RightArrow, "→"),
        (Key::UpArrow, "↑"),
        (Key::DownArrow, "↓"),
        (Key::CapsLock, "Caps Lock"),
        (Key::ScrollLock, "Scroll Lock"),
        (Key::Pause, "Pause"),
        (Key::SysReq, "Print Screen"),
        (Key::Stop, "Stop"),
        (Key::Menu, "Menu"),
        (Key::Back, "Back"),
    ]
    .into_iter()
    .find_map(|(code, caption)| (key == char::from(code)).then_some(caption))
    .map_or_else(|| text.to_ascii_uppercase(), str::to_owned)
}
