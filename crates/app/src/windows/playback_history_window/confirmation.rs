//! Keep confirmation and its operation attached to the History window.
use super::{
    PlaybackHistoryWindow, WindowConnection, clear_history_selection, report, selection, trash,
};
use riina_ui::{PlaybackHistoryConfirmation, PlaybackHistoryConfirmationKind as ConfirmationKind};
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
        confirmation: PlaybackHistoryConfirmation,
    ) {
        let mut pending = self.0.borrow_mut();
        if pending.is_some() {
            return;
        }
        *pending = Some(action);
        drop(pending);
        window.set_pending_confirmation(confirmation);
    }

    pub(super) fn remove(&self, window: &PlaybackHistoryWindow, paths: Vec<String>) {
        if paths.is_empty() {
            return;
        }
        let count = i32::try_from(paths.len()).unwrap_or(i32::MAX);
        self.request(
            window,
            Action::Remove(paths),
            PlaybackHistoryConfirmation {
                kind: ConfirmationKind::Remove,
                count,
                ..Default::default()
            },
        );
    }

    pub(super) fn trash(&self, window: &PlaybackHistoryWindow, paths: Vec<PathBuf>) {
        let items = paths.into_iter().collect::<BTreeSet<_>>();
        let Some(first) = items.first() else {
            window.set_status_text(window.get_no_trash_target_message());
            return;
        };
        let filename = if items.len() == 1 {
            first
                .file_name()
                .unwrap_or(first.as_os_str())
                .to_string_lossy()
                .as_ref()
                .into()
        } else {
            slint::SharedString::default()
        };
        let count = i32::try_from(items.len()).unwrap_or(i32::MAX);
        self.request(
            window,
            Action::Trash(items),
            PlaybackHistoryConfirmation {
                kind: ConfirmationKind::Trash,
                count,
                filename,
            },
        );
    }
}

pub(super) fn connect(
    window: &PlaybackHistoryWindow,
    context: &WindowConnection,
    selection_anchor: selection::Anchor,
) {
    window.set_use_recycle_bin(cfg!(target_os = "windows"));
    let pending = context.confirmation.clone();
    let weak = window.as_weak();
    window.on_clear_history(move || {
        if let Some(window) = weak.upgrade() {
            pending.request(
                &window,
                Action::Clear,
                PlaybackHistoryConfirmation {
                    kind: ConfirmationKind::Clear,
                    ..Default::default()
                },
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
        window.set_pending_confirmation(Default::default());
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
    use i_slint_backend_testing::ElementHandle;
    use riina_core::playback_history::Entry;
    use slint::platform::{Key, WindowEvent};
    use std::{
        cell::Cell,
        rc::{Rc, Weak},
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
        window.set_has_expanded_groups(true);
        let collapses = Rc::new(Cell::new(0));
        let requested = collapses.clone();
        window.on_collapse_all_groups(move || requested.set(requested.get() + 1));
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
        slint::platform::update_timers_and_animations();
        let background = |label| {
            let element = ElementHandle::find_by_accessible_label(&window, label)
                .next()
                .unwrap_or_else(|| panic!("Missing History control {label}"));
            assert_eq!(element.accessible_enabled(), Some(false), "{label}");
            element
        };
        background("Folder & Website").invoke_accessible_default_action();
        background("Collapse All").invoke_accessible_default_action();
        background("Progress column width").invoke_accessible_increment_action();
        assert_eq!(window.get_group_mode(), 0);
        assert_eq!(collapses.get(), 0);
        assert_eq!(window.get_progress_column_width(), 145.0);
        window.invoke_clear_history();
        assert_eq!(window.get_confirmation_button().as_str(), "Remove");
        press(Key::Return.into());
        assert!(!window.get_confirmation_visible());
        assert_eq!(remaining(), 2);
        ElementHandle::find_by_accessible_label(&window, "Collapse All")
            .next()
            .unwrap()
            .invoke_accessible_default_action();
        assert_eq!(collapses.get(), 1);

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
