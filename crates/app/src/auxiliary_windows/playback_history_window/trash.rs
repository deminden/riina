//! Move confirmed History targets through the platform trash service.
use super::{PlaybackHistoryWindow, WindowConnection, availability::LocalSource, refresh, report};
use slint::ComponentHandle;
use std::{
    cmp::Reverse,
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub(super) fn start(
    window: &PlaybackHistoryWindow,
    items: BTreeSet<PathBuf>,
    connection: &WindowConnection,
) {
    let weak = window.as_weak();
    let history = connection.archive.history.clone();
    let groups = connection.collapsed_groups.clone();
    let availability = connection.availability.clone();
    let task = crate::background::spawn_named("riina-history-trash-selection", move || {
        let count = items.len();
        let moved = move_items(items, |path| ::trash::delete(path).is_ok());
        if moved > 0 {
            riina_core::sync::lock(&history).files_changed();
        } else {
            availability.recheck();
        }
        // Fails only after the event loop has closed, when the update has no recipient.
        let _ = crate::background::to_ui(weak, move |window| {
            if moved > 0 && window.window().is_visible() {
                availability.clear();
                refresh(&window, &history, &groups, &availability);
            }
            let items = if moved == 1 {
                "1 item".to_owned()
            } else {
                format!("{moved} items")
            };
            let trash_name = crate::platform::system_trash_name();
            let message = format!("Moved {items} to the {trash_name}");
            if moved == count {
                window.set_status_text(message.into());
            } else {
                report(
                    &window,
                    format!(
                        "{message}. Could not move {} of {count} selected items.",
                        count - moved
                    ),
                );
            }
        });
    });
    if let Err(error) = task {
        report(
            window,
            format!("Could not start the playback history trash worker: {error}"),
        );
    }
}

fn move_items(items: BTreeSet<PathBuf>, mut move_one: impl FnMut(&Path) -> bool) -> usize {
    let mut items = items.into_iter().collect::<Vec<_>>();
    // Handle a separately selected child before moving its containing folder.
    items.sort_by_cached_key(|path| Reverse(path.components().count()));
    items
        .iter()
        .filter(|path| LocalSource::read(path) != LocalSource::Unavailable && move_one(path))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_selected_folders_and_files_including_selected_descendants() -> std::io::Result<()> {
        let directory = riina_test_support::TempDir::new("history-trash-items")?;
        let folder = directory.path().join("Saved folder");
        let moved = directory.path().join("Moved items");
        std::fs::create_dir(&folder)?;
        std::fs::create_dir(&moved)?;
        let child = folder.join("Selected.avi");
        let retained = directory.path().join("Retained.avi");
        let missing = folder.join("Already gone.avi");
        std::fs::write(&child, b"selected")?;
        std::fs::write(folder.join("Also in folder.avi"), b"unselected child")?;
        std::fs::write(&retained, b"outside selection")?;

        assert_eq!(
            move_items(BTreeSet::from([folder.clone(), child, missing]), |path| {
                path.file_name()
                    .is_some_and(|name| std::fs::rename(path, moved.join(name)).is_ok())
            },),
            2
        );
        assert!(!folder.exists());
        assert_eq!(std::fs::read(moved.join("Selected.avi"))?, b"selected");
        assert_eq!(
            std::fs::read(moved.join("Saved folder").join("Also in folder.avi"))?,
            b"unselected child"
        );
        assert_eq!(std::fs::read(&retained)?, b"outside selection");
        Ok(())
    }
}
