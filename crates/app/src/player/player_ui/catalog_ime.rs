//! Connect the focused table to the platform input method.
use super::type_selection::{TypeSelection, TypeSelectionResult, TypeSelectionText};
use crate::PlayerWindow;
#[cfg(target_os = "linux")]
use crate::platform;
use riina_ui::{
    CatalogInputOwner, CatalogSelection, CatalogTypeSelect, PlayerControlActions,
    PlayerDialogState, PlaylistPluginPopupState, TrackText,
};
use slint::{
    ComponentHandle, Model,
    winit_030::{
        WinitWindowAccessor,
        winit::{
            dpi::{LogicalPosition, LogicalSize},
            window::ImePurpose,
        },
    },
};
#[cfg(target_os = "linux")]
use std::rc::Rc;
use std::{
    cell::{Cell, RefCell},
    time::Instant,
};

pub(super) fn install(app: &PlayerWindow) {
    install_track_matcher(app);
    let weak = app.as_weak();
    let active = Cell::new(false);
    #[cfg(target_os = "linux")]
    let commit: Rc<platform::CatalogImeCommit> = {
        let player = weak.clone();
        Rc::new(move |text| {
            if let Some(app) = player.upgrade() {
                commit(&app, text);
            }
        })
    };
    app.global::<CatalogTypeSelect>()
        .on_input_method(move |target| {
            if let Some(app) = weak.upgrade() {
                app.window().with_winit_window(|window| {
                    #[cfg(target_os = "linux")]
                    if platform::set_catalog_ime(window, &target, &commit) {
                        return;
                    }
                    let target_active = target.owner != CatalogInputOwner::None;
                    if active.replace(target_active) != target_active {
                        if target_active {
                            window.set_ime_purpose(ImePurpose::Normal);
                        }
                        // Windows needs the input context attached before it can
                        // accept the candidate position. A move keeps that context.
                        window.set_ime_allowed(target_active);
                    }
                    if target_active {
                        window.set_ime_cursor_area(
                            LogicalPosition::new(target.x, target.y),
                            LogicalSize::new(1.0, target.height),
                        );
                    }
                });
            }
        });
}

pub(super) fn refresh(app: &PlayerWindow) {
    let input = app.global::<CatalogTypeSelect>();
    let target = input.get_target();
    if target.owner != CatalogInputOwner::None {
        input.invoke_input_method(target);
    }
}

fn install_track_matcher(app: &PlayerWindow) {
    let input = app.global::<CatalogTypeSelect>();
    let matcher = std::rc::Rc::new(RefCell::new(TypeSelection::default()));
    let prefix = matcher.clone();
    input.on_reset_track_prefix(move || prefix.borrow_mut().reset(Instant::now()));
    let weak = app.as_weak();
    input.on_find_track_prefix(move |current, text| {
        let (Some(app), Ok(index)) = (weak.upgrade(), usize::try_from(current)) else {
            return -1;
        };
        let rows = app.global::<CatalogTypeSelect>().get_tracks();
        let none = app.global::<TrackText>().get_none();
        let result = matcher.borrow_mut().find(
            &rows,
            index,
            text.as_str(),
            Instant::now(),
            TypeSelectionText::Track {
                none: none.as_str(),
            },
        );
        match result {
            TypeSelectionResult::Unhandled => -1,
            TypeSelectionResult::Unchanged => current,
            TypeSelectionResult::Selected(index) => i32::try_from(index).unwrap_or(-1),
        }
    });
}

pub(super) fn commit(app: &PlayerWindow, text: &str) -> bool {
    if app.global::<PlayerDialogState>().get_dialog_open()
        || app.global::<PlaylistPluginPopupState>().get_shown()
        || app.global::<PlayerControlActions>().get_mpv_console_ready()
    {
        return false;
    }
    let input = app.global::<CatalogTypeSelect>();
    match input.get_target().owner {
        CatalogInputOwner::None => false,
        CatalogInputOwner::Playlist => super::playlist_actions::commit_playlist_prefix(app, text),
        CatalogInputOwner::Track => commit_track_prefix(&input, text),
    }
}

fn commit_track_prefix(input: &CatalogTypeSelect<'_>, text: &str) -> bool {
    if input.get_track_kind() == CatalogSelection::Unknown {
        return false;
    }
    let rows = input.get_tracks();
    let pending = input.get_committed_track_token();
    let current = if pending.is_empty() {
        input.get_track_cursor()
    } else {
        rows.iter()
            .position(|row| row.token == pending)
            .and_then(|index| i32::try_from(index).ok())
            .unwrap_or_else(|| input.get_track_cursor())
    };
    let matched = input.invoke_find_track_prefix(current, text.into());
    if let Ok(index) = usize::try_from(matched) {
        if matched != current
            && let Some(row) = rows.row_data(index)
        {
            input.set_committed_track_token(row.token);
        }
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CatalogRow;

    #[test]
    fn track_composition_continues_from_a_pending_match_and_rejects_late_commits()
    -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        install_track_matcher(&app);
        let input = app.global::<CatalogTypeSelect>();
        let rows = ["Intro", "Étoile One", "Étoile Two"]
            .into_iter()
            .enumerate()
            .map(|(index, label)| CatalogRow {
                token: index.to_string().into(),
                label: label.into(),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        input.set_tracks(slint::ModelRc::new(slint::VecModel::from(rows)));
        input.set_track_kind(CatalogSelection::SecondarySubtitle);
        input.set_track_cursor(0);
        input.set_target(riina_ui::CatalogImeTarget {
            owner: CatalogInputOwner::Track,
            ..Default::default()
        });
        assert!(commit(&app, "e\u{301}"));
        assert_eq!(input.get_committed_track_token(), "1");
        assert!(commit(&app, "toile t"));
        assert_eq!(input.get_committed_track_token(), "2");
        app.global::<PlayerDialogState>().set_dialog_open(true);
        assert!(!commit(&app, "wo"));
        app.global::<PlayerDialogState>().set_dialog_open(false);
        input.set_target(riina_ui::CatalogImeTarget::default());
        assert!(!commit(&app, "wo"));
        Ok(())
    }
}
