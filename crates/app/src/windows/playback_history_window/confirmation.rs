//! Keep confirmation and its operation attached to the History window.
use super::{
    PlaybackHistoryWindow, WindowConnection, clear_history_selection, report, selection, trash,
};
use slint::ComponentHandle;
use std::{cell::RefCell, collections::BTreeSet, path::PathBuf};

enum Action {
    Clear,
    Remove(Vec<String>),
    Trash(BTreeSet<PathBuf>),
}

#[derive(Default)]
pub(super) struct Session(RefCell<Option<Action>>);

impl Session {
    fn request(
        &self,
        window: &PlaybackHistoryWindow,
        action: Action,
        title: &str,
        description: String,
        button: &str,
    ) {
        let mut pending = self.0.borrow_mut();
        if pending.is_some() {
            return;
        }
        *pending = Some(action);
        drop(pending);
        window.set_confirmation_title(title.into());
        window.set_confirmation_description(description.into());
        window.set_confirmation_button(button.into());
        window.set_confirmation_visible(true);
    }

    pub(super) fn remove(&self, window: &PlaybackHistoryWindow, paths: Vec<String>) {
        let description = match paths.len() {
            0 => return,
            1 => "Remove this item from the playback history?".to_owned(),
            count => format!("Remove {count} items from the playback history?"),
        };
        self.request(
            window,
            Action::Remove(paths),
            "Remove from Playback History",
            description,
            "Remove",
        );
    }

    pub(super) fn trash(&self, window: &PlaybackHistoryWindow, paths: Vec<PathBuf>) {
        let items = paths.into_iter().collect::<BTreeSet<_>>();
        let trash_name = crate::platform::system_trash_name();
        let Some(first) = items.first() else {
            window.set_status_text(
                format!("Select an available local file or folder to move to the {trash_name}")
                    .into(),
            );
            return;
        };
        let description = if items.len() == 1 {
            let name = first
                .file_name()
                .unwrap_or(first.as_os_str())
                .to_string_lossy();
            format!("Move {name} to the {trash_name}?")
        } else {
            format!("Move {} items to the {trash_name}?", items.len())
        };
        self.request(
            window,
            Action::Trash(items),
            "Move to Trash",
            description,
            "Move to Trash",
        );
    }
}

pub(super) fn connect(
    window: &PlaybackHistoryWindow,
    context: &WindowConnection,
    selection_anchor: selection::Anchor,
) {
    let pending = context.confirmation.clone();
    let weak = window.as_weak();
    window.on_clear_history(move || {
        if let Some(window) = weak.upgrade() {
            pending.request(
                &window,
                Action::Clear,
                "Clear Playback History",
                "Delete all recent playback history?".to_owned(),
                "Clear",
            );
        }
    });

    let context = context.clone();
    let weak = window.as_weak();
    window.on_answer_confirmation(move |accepted| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let action = context.confirmation.0.borrow_mut().take();
        window.set_confirmation_visible(false);
        if !accepted || !window.window().is_visible() {
            return;
        }
        match action {
            Some(Action::Clear) => clear_history(&window, &selection_anchor, &context),
            Some(Action::Remove(paths)) => {
                remove_history_entries(&window, paths, &selection_anchor, &context);
            }
            Some(Action::Trash(items)) => {
                trash::start(&window, items, &context);
            }
            None => {}
        }
    });
}

fn clear_history(
    window: &PlaybackHistoryWindow,
    anchor: &selection::Anchor,
    context: &WindowConnection,
) {
    let cleared = context
        .archive
        .history
        .lock()
        .map_err(|_| "playback history lock poisoned".to_owned())
        .and_then(|mut history| {
            let removed = history.clear(&context.archive.preferences_path)?;
            Ok((removed, history.entries().to_vec()))
        });
    match cleared {
        Ok((removed, entries)) => {
            let sync_error = context.sync_plugins(&entries).err();
            clear_history_selection(window, anchor);
            context
                .collapsed_groups
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clear();
            context.refresh(window);
            window.set_status_text(
                match sync_error {
                    Some(error) => {
                        format!("History cleared, but plugins could not be updated: {error}")
                    }
                    None => format!("Playback history cleared ({removed} entries removed)"),
                }
                .into(),
            );
        }
        Err(error) => {
            report(window, format!("Could not clear playback history: {error}"));
        }
    }
}

fn remove_history_entries(
    window: &PlaybackHistoryWindow,
    paths: Vec<String>,
    selection_anchor: &selection::Anchor,
    connection: &WindowConnection,
) {
    let result = connection
        .archive
        .history
        .lock()
        .map_err(|_| "playback history lock poisoned".to_owned())
        .and_then(|mut history| {
            let removed = history.remove_paths(paths.iter().map(String::as_str))?;
            let sync_error = if removed > 0 {
                let entries = history.entries().to_vec();
                drop(history);
                connection.sync_plugins(&entries).err()
            } else {
                None
            };
            Ok::<_, String>((removed, sync_error))
        });
    match result {
        Ok((removed, sync_error)) if removed > 0 => {
            clear_history_selection(window, selection_anchor);
            connection.refresh(window);
            if let Some(error) = sync_error {
                report(
                    window,
                    format!("History was removed, but plugins could not be updated: {error}"),
                );
            }
        }
        Ok((_, _)) => window.set_status_text("The history items were already removed".into()),
        Err(error) => report(window, format!("Could not remove history items: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback_history::PlaybackHistoryState;
    use crate::playback_history_window::Archive;
    use riina_core::playback_history::Entry;
    use slint::platform::{Key, WindowEvent};
    use std::{
        rc::Weak,
        sync::{Arc, Mutex},
    };

    #[test]
    fn history_confirmation_defaults_to_cancel_and_consumes_only_one_action() {
        i_slint_backend_testing::init_no_event_loop();
        let window = PlaybackHistoryWindow::new().unwrap();
        let paths = [
            "https://example.test/first.mp4",
            "https://example.test/second.mp4",
        ];
        let entries = paths.map(|path| Entry {
            path: path.into(),
            title: None,
            watch_later_key: None,
            date_ms: 0,
            duration: 30.0,
            progress: None,
        });
        let archive = Archive {
            history: Arc::new(Mutex::new(PlaybackHistoryState::with_persistence(
                entries.to_vec(),
                None,
                None,
            ))),
            preferences_path: PathBuf::new(),
        };
        let connection = WindowConnection {
            archive,
            collapsed_groups: Arc::default(),
            owner: Weak::new(),
            confirmation: Default::default(),
            availability: Default::default(),
        };
        connect(&window, &connection, selection::Anchor::default());
        window.show().unwrap();
        let press = |text: slint::SharedString| {
            slint::platform::update_timers_and_animations();
            window
                .window()
                .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            window
                .window()
                .dispatch_event(WindowEvent::KeyReleased { text });
        };
        let remaining = || {
            riina_core::sync::lock(&connection.archive.history)
                .entries()
                .len()
        };

        connection
            .confirmation
            .remove(&window, vec![paths[0].into()]);
        window.invoke_clear_history();
        assert_eq!(window.get_confirmation_button().as_str(), "Remove");
        press(Key::Return.into());
        assert!(!window.get_confirmation_visible());
        assert_eq!(remaining(), 2);

        connection
            .confirmation
            .remove(&window, vec![paths[0].into()]);
        press(Key::Tab.into());
        press(Key::Return.into());
        assert!(!window.get_confirmation_visible());
        assert_eq!(remaining(), 1);
        window.invoke_answer_confirmation(true);
        assert_eq!(remaining(), 1);
        assert_eq!(
            riina_core::sync::lock(&connection.archive.history).entries()[0].path,
            paths[1]
        );

        window.invoke_clear_history();
        press(Key::Escape.into());
        assert!(!window.get_confirmation_visible());
        assert_eq!(remaining(), 1);
        let folder = riina_test_support::TempDir::new("history-trash-cancelled-folder").unwrap();
        let path = folder.path().to_path_buf();
        connection
            .confirmation
            .trash(&window, vec![path.clone(), path.clone()]);
        assert!(window.get_confirmation_visible());
        assert_eq!(window.get_confirmation_button(), "Move to Trash");
        press(Key::Return.into());
        assert!(!window.get_confirmation_visible());
        assert!(path.is_dir());
        window.hide().unwrap();
    }
}
