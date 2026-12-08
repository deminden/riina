//! Supply dynamic Plugin submenus to Slint's native and in-window menu presenters.
use slint_runtime::private_unstable_api::re_exports::{
    ItemTreeRc, Menu, MenuEntry, MenuFromItemTree as SlintMenu, MenuVTable, MenuVTable_static,
    Property, SharedString, SharedVector, vtable,
};
use std::{cell::RefCell, iter::Peekable, pin::Pin};

const PLUGIN_ROOT: &str = "\u{1f}riina-plugin-menu:";
const ROW_PREFIX: &str = "\u{1f}riina-plugin-row:";
const OBSERVED_CHECK: &str = "\u{1e}riina-observed-check\u{1e}";
const TOP_LEVEL_LIMIT: usize = 5;

thread_local! {
    static CAPTURE: RefCell<Option<Vec<ItemTreeRc>>> = const { RefCell::new(None) };
}

pub(crate) fn capture_bar<T>(
    create: impl FnOnce() -> Result<T, slint_runtime::PlatformError>,
) -> Result<(T, ItemTreeRc), slint_runtime::PlatformError> {
    CAPTURE.replace(Some(Vec::new()));
    let component = create();
    let trees = CAPTURE.take().unwrap_or_default();
    let component = component?;
    let [tree]: [ItemTreeRc; 1] = trees.try_into().map_err(|_| {
        slint_runtime::PlatformError::Other("Expected one generated playback menu bar".into())
    })?;
    Ok((component, tree))
}

pub(crate) struct MenuFromItemTree {
    source: SlintMenu,
    plugin: RefCell<PluginMenu>,
    refresh: Pin<Box<Property<()>>>,
}

impl MenuFromItemTree {
    pub(crate) fn new(item_tree: ItemTreeRc) -> Self {
        Self::wrap(SlintMenu::new(item_tree))
    }

    pub(crate) fn new_with_condition_and_visible(
        item_tree: ItemTreeRc,
        condition: impl Fn() -> bool + 'static,
        visible: impl Fn() -> bool + 'static,
    ) -> Self {
        CAPTURE.with_borrow_mut(|capture| {
            if let Some(trees) = capture {
                trees.push(item_tree.clone());
            }
        });
        Self::wrap(SlintMenu::new_with_condition_and_visible(
            item_tree, condition, visible,
        ))
    }

    fn wrap(source: SlintMenu) -> Self {
        Self {
            source,
            plugin: RefCell::default(),
            refresh: Box::pin(Property::default()),
        }
    }

    fn update_plugin(&self, root: &MenuEntry, overflow_label: &str) {
        let mut plugin = self.plugin.borrow_mut();
        if plugin.root.as_ref() == Some(&root.id) {
            return;
        }
        let mut rows = SharedVector::default();
        self.source.sub_menu(Some(root), &mut rows);
        *plugin = PluginMenu::new(root.id.clone(), rows, overflow_label);
    }
}

impl Menu for MenuFromItemTree {
    fn sub_menu(&self, parent: Option<&MenuEntry>, result: &mut SharedVector<MenuEntry>) {
        self.refresh.as_ref().get();
        let mut roots = SharedVector::default();
        self.source.sub_menu(None, &mut roots);
        let plugin = roots.iter().enumerate().find_map(|(index, entry)| {
            let payload = entry.title.strip_prefix(PLUGIN_ROOT)?;
            let (title, overflow) = payload.split_once('\u{1f}')?;
            Some((index, SharedString::from(title), overflow))
        });
        if let Some((index, _, overflow)) = &plugin {
            self.update_plugin(&roots[*index], overflow);
        } else {
            self.plugin.replace(PluginMenu::default());
        }
        *result = match parent {
            None => {
                if let Some((index, title, _)) = plugin {
                    roots.make_mut_slice()[index].title = title;
                }
                roots
            }
            Some(parent) => self
                .plugin
                .borrow()
                .children
                .get(&parent.id)
                .cloned()
                .unwrap_or_else(|| {
                    let mut entries = SharedVector::default();
                    self.source.sub_menu(Some(parent), &mut entries);
                    project_observed_checks(&mut entries);
                    entries
                }),
        };
    }

    fn activate(&self, entry: &MenuEntry) {
        let plugin = self.plugin.borrow();
        if plugin.children.contains_key(&entry.id) {
            return;
        }
        let restore_check = entry.checkable || plugin.checked.contains(&entry.id);
        drop(plugin);
        self.source.activate(entry);
        if restore_check {
            // Muda toggles its own row before dispatch. Restore the projected state
            // even when the action is cancelled or the engine rejects the edit.
            self.refresh.mark_dirty();
        }
    }

    fn visible(&self) -> bool {
        self.source.visible()
    }
}

MenuVTable_static!(static ADAPTED_MENU for MenuFromItemTree);

fn project_observed_checks(entries: &mut SharedVector<MenuEntry>) {
    // Leave branches with ordinary entries shared with the Slint menu tree.
    for index in 0..entries.len() {
        if let Some(title) = entries[index].title.strip_prefix(OBSERVED_CHECK) {
            let title = title.into();
            let entry = &mut entries.make_mut_slice()[index];
            entry.title = title;
            entry.checkable = true;
        }
    }
}

#[derive(Default)]
struct PluginMenu {
    root: Option<SharedString>,
    children: std::collections::BTreeMap<SharedString, SharedVector<MenuEntry>>,
    checked: std::collections::BTreeSet<SharedString>,
}

impl PluginMenu {
    fn new(root: SharedString, rows: SharedVector<MenuEntry>, overflow_label: &str) -> Self {
        let mut menu = Self {
            root: Some(root.clone()),
            ..Self::default()
        };
        let entries = menu.level(
            &mut with_overflow(rows, overflow_label).into_iter().peekable(),
            0,
        );
        menu.children.insert(root, entries);
        menu
    }

    fn level(
        &mut self,
        rows: &mut Peekable<impl Iterator<Item = MenuEntry>>,
        depth: u8,
    ) -> SharedVector<MenuEntry> {
        let mut entries = SharedVector::<MenuEntry>::default();
        while let Some(mut entry) = rows.next_if(|entry| row_depth(entry) == depth) {
            if let Some(RowTitle { kind, label, .. }) = decode_title(&entry.title) {
                let label = SharedString::from(label);
                entry.is_separator = kind == "s";
                entry.checkable = entry.checked && kind == "a";
                if entry.checkable {
                    self.checked.insert(entry.id.clone());
                }
                if kind == "b" {
                    let children = self.level(rows, depth + 1);
                    entry.has_sub_menu = true;
                    self.children.insert(entry.id.clone(), children);
                }
                entry.title = label;
            }
            if !entry.is_separator
                || entries
                    .last()
                    .is_some_and(|previous| !previous.is_separator)
            {
                entries.push(entry);
            }
        }
        if entries.last().is_some_and(|entry| entry.is_separator) {
            entries.pop();
        }
        entries
    }
}

fn row_depth(entry: &MenuEntry) -> u8 {
    decode_title(&entry.title).map_or(0, |title| title.depth)
}

/// An encoded menu row title: nesting depth, row kind and visible label.
struct RowTitle<'a> {
    depth: u8,
    kind: &'a str,
    label: &'a str,
}

fn decode_title(title: &str) -> Option<RowTitle<'_>> {
    let (depth, payload) = title.strip_prefix(ROW_PREFIX)?.split_once(':')?;
    let (kind, label) = payload.split_once(':')?;
    Some(RowTitle {
        depth: depth.parse().ok()?,
        kind,
        label,
    })
}

fn with_overflow(rows: SharedVector<MenuEntry>, overflow_label: &str) -> Vec<MenuEntry> {
    let mut result = Vec::with_capacity(rows.len());
    let mut count = 0;
    for mut row in rows {
        match decode_title(&row.title) {
            Some(RowTitle {
                depth: 0,
                kind: "h",
                ..
            })
            | None => count = 0,
            Some(RowTitle {
                depth,
                kind,
                label: title,
            }) => {
                if depth == 0 {
                    count += 1;
                    if count == TOP_LEVEL_LIMIT + 1 {
                        result.push(MenuEntry {
                            id: format!("more:{}", row.id).into(),
                            title: format!("{ROW_PREFIX}0:b:{overflow_label}").into(),
                            enabled: true,
                            ..Default::default()
                        });
                    }
                }
                if count > TOP_LEVEL_LIMIT {
                    row.title = format!("{ROW_PREFIX}{}:{kind}:{title}", depth + 1).into();
                }
            }
        }
        result.push(row);
    }
    result
}
