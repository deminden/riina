//! Save the viewer's log records at the point the destination is confirmed.
use super::{LogViewerWindow, View};
use crate::{
    platform,
    ui_dialogs::{SaveFile, dialog_text},
};
use riina_ui::{FilePurpose, LogExportScope};
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};
use std::{cell::RefCell, path::Path, rc::Rc};

pub(super) fn bind(window: &LogViewerWindow, view: &Rc<RefCell<View>>, preferences: &Path) {
    let weak = window.as_weak();
    let state = view.clone();
    let sources = [
        preferences.with_file_name("native-player.log"),
        preferences.with_file_name("riina.log"),
    ];
    window.on_save_logs(move |scope| {
        let Some(window) = weak
            .upgrade()
            .filter(|window| !window.get_save_in_progress())
        else {
            return;
        };
        let (purpose, filename, saved) = match scope {
            LogExportScope::Filtered => (
                FilePurpose::SaveFilteredLogs,
                "riina-filtered.log",
                "Filtered logs saved",
            ),
            LogExportScope::Complete => (FilePurpose::SaveLogs, "riina-export.log", "Logs saved"),
        };
        let (title, filter) = dialog_text(&window, purpose);
        let weak = window.as_weak();
        let sources = sources.clone();
        let view = state.clone();
        window.set_save_in_progress(true);
        window.set_feedback_text("".into());
        if let Err(error) = slint::spawn_local(async move {
            let Some(window) = weak.upgrade() else { return };
            let choice = async {
                let owner = window
                    .window()
                    .winit_window()
                    .await
                    .map_err(|error| error.to_string())?;
                platform::auxiliary_dialogs::save_file(
                    owner,
                    SaveFile {
                        title,
                        name: filename.into(),
                        filter,
                        extension: "log".into(),
                        alternate_extensions: &["txt"],
                    },
                )
                .await
                .map_err(String::from)
            }
            .await;

            match choice {
                Ok(Some(path)) => {
                    let snapshot = confirmed_records(&mut view.borrow_mut(), &window, scope);
                    if snapshot.is_empty() {
                        window.set_save_in_progress(false);
                        window.set_feedback_text("There are no log entries to save".into());
                        return;
                    }
                    let weak = window.as_weak();
                    if let Err(error) =
                        crate::background::spawn_named("riina-log-export", move || {
                            let result = if is_source(&path, &sources) {
                                Err("Choose a file outside the active logs".into())
                            } else {
                                platform::save_preferences(&path, &snapshot)
                                    .map(|()| format!("{saved} · {}", path.display()))
                                    .map_err(|error| error.to_string())
                            };
                            // Fails only after the event loop has closed, when the update has no recipient.
                            let _ = crate::background::to_ui(weak, move |window| {
                                window.set_save_in_progress(false);
                                match result {
                                    Ok(message) => window.set_feedback_text(message.into()),
                                    Err(error) => report(&window, &error),
                                }
                            });
                        })
                    {
                        report(&window, &error);
                    }
                }
                Ok(None) => window.set_save_in_progress(false),
                Err(error) => report(&window, &error),
            }
        }) {
            report(&window, &error);
        }
    });
}

pub(super) fn confirmed_records(
    window_view: &mut View,
    window: &LogViewerWindow,
    scope: LogExportScope,
) -> String {
    window_view.refresh(window, false);
    window_view.export(window, scope)
}

fn is_source(path: &Path, sources: &[std::path::PathBuf]) -> bool {
    let canonical = path.canonicalize().ok();
    sources.iter().any(|source| {
        source == path
            || canonical
                .as_ref()
                .is_some_and(|path| source.canonicalize().is_ok_and(|source| source == *path))
    })
}

fn report(window: &LogViewerWindow, error: &dyn std::fmt::Display) {
    window.set_save_in_progress(false);
    window.set_feedback_text(format!("Could not save logs: {error}").into());
}
