use super::{super::super::catalog::playlist, *};
use crate::player_ui::catalog_ime::commit;
use riina_core::{Playback, PlaylistEntry, SelectionKeys};
use riina_ui::{CatalogImeTarget, CatalogInputOwner, CatalogTypeSelect};

fn publish(app: &PlayerWindow, ids: &[i64]) {
    let playlist = ids.iter().map(|&id| PlaylistEntry {
        id,
        filename: format!("clip-{id}.mkv"),
        title: None,
        current: id == 10,
        playing: id == 10,
    });
    playlist::update(
        app,
        &Playback {
            playlist: playlist.collect::<Vec<_>>().into(),
            ..Playback::default()
        },
        &playlist::MetadataSnapshot::default(),
    );
}

fn select(app: &PlayerWindow, index: i32, keys: SelectionKeys) {
    app.playlist_interaction()
        .invoke_select_row(index, keys.add, keys.range);
}

fn assert_selection(app: &PlayerWindow, expected: &[&str]) {
    let rows = app.catalog_state().get_playlist();
    let tokens = app.playlist_interaction().get_selected_playlist_tokens();
    let selected = rows
        .iter()
        .filter(|row| row.selected)
        .map(|row| row.token)
        .collect::<Vec<_>>();
    assert_eq!(
        selected
            .iter()
            .map(SharedString::as_str)
            .collect::<Vec<_>>(),
        expected
    );
    let live_tokens: HashSet<_> = tokens.iter().collect();
    assert_eq!(live_tokens, selected.into_iter().collect());
}

#[test]
fn committed_composition_selects_a_title_only_in_the_focused_playlist()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    Selection::install(&app);
    publish(&app, &[10, 20, 30]);
    let rows = app.catalog_state().get_playlist();
    let mut target = rows.row_data(2).unwrap();
    target.label = "Étoile du Nord".into();
    rows.set_row_data(2, target);
    let sidebar = app.sidebar_state();
    if sidebar.get_playlist_at_leading() {
        sidebar.set_leading_sidebar(4);
    } else {
        sidebar.set_sidebar(4);
    }

    let prefix = "e\u{301}toile du";
    let interaction = app.playlist_interaction();
    assert!(!commit(&app, prefix));
    interaction.set_focused_playlist_token("10".into());
    // The row is remembered after window deactivation, but its IME is inactive.
    assert!(!commit(&app, prefix));
    app.global::<CatalogTypeSelect>()
        .set_target(CatalogImeTarget {
            owner: CatalogInputOwner::Playlist,
            ..Default::default()
        });
    interaction.set_focused_playlist_viewport(riina_ui::PlaylistViewport::Music);
    assert!(!commit(&app, prefix));
    interaction.set_focused_playlist_viewport(sidebar.get_playlist_viewport());
    let dialog = app.dialog_state();
    dialog.set_dialog_open(true);
    assert!(!commit(&app, prefix));
    dialog.set_dialog_open(false);
    assert!(commit(&app, prefix));
    assert_selection(&app, &["30"]);
    assert_eq!(interaction.get_rebuild_focus_target(), "30");
    assert!(rows.row_data(0).unwrap().playing);
    Ok(())
}

#[test]
fn range_rebases_to_a_surviving_selected_row_after_a_playlist_refresh()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    Selection::install(&app);
    publish(&app, &[10, 20, 30, 40, 50, 60]);
    select(&app, 1, SelectionKeys::PLAIN);
    select(
        &app,
        3,
        SelectionKeys {
            add: false,
            range: true,
        },
    );
    assert_selection(&app, &["20", "30", "40"]);

    publish(&app, &[10, 30, 35, 40, 50, 60]);
    assert_selection(&app, &["30", "40"]);
    select(
        &app,
        4,
        SelectionKeys {
            add: false,
            range: true,
        },
    );
    assert_selection(&app, &["40", "50"]);
    select(
        &app,
        1,
        SelectionKeys {
            add: false,
            range: true,
        },
    );
    assert_selection(&app, &["30", "35", "40"]);

    // Another insertion can shift the saved anchor's index without changing its identity.
    publish(&app, &[10, 25, 30, 35, 40, 50, 60]);
    select(
        &app,
        6,
        SelectionKeys {
            add: false,
            range: true,
        },
    );
    select(&app, -1, SelectionKeys::PLAIN);
    select(&app, 7, SelectionKeys::PLAIN);
    assert_selection(&app, &["40", "50", "60"]);
    Ok(())
}

#[test]
fn shift_sets_a_new_anchor_and_select_all_reuses_the_focused_entry()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let selection = Selection::install(&app);
    publish(&app, &[10, 20, 30, 40, 50]);
    select(
        &app,
        2,
        SelectionKeys {
            add: false,
            range: true,
        },
    );
    select(
        &app,
        4,
        SelectionKeys {
            add: false,
            range: true,
        },
    );
    assert_selection(&app, &["30", "40", "50"]);
    select(
        &app,
        2,
        SelectionKeys {
            add: true,
            range: false,
        },
    );
    assert_selection(&app, &["40", "50"]);
    select(
        &app,
        0,
        SelectionKeys {
            add: true,
            range: true,
        },
    );
    assert_selection(&app, &["10", "20", "30", "40", "50"]);

    let rows = app.catalog_state().get_playlist();
    selection.select_all(&app, &rows, "30".into());
    select(
        &app,
        4,
        SelectionKeys {
            add: false,
            range: true,
        },
    );
    assert_selection(&app, &["30", "40", "50"]);
    app.playlist_interaction().invoke_clear_selection();
    assert_selection(&app, &[]);
    select(
        &app,
        1,
        SelectionKeys {
            add: false,
            range: true,
        },
    );
    select(
        &app,
        3,
        SelectionKeys {
            add: false,
            range: true,
        },
    );
    assert_selection(&app, &["20", "30", "40"]);
    Ok(())
}

#[test]
fn type_selection_updates_the_observed_model_without_changing_the_playing_row()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    Selection::install(&app);
    publish(&app, &[10, 20, 30]);
    let interaction = app.playlist_interaction();
    assert_eq!(interaction.invoke_type_select(0, "clip-30".into()), 2);
    assert_selection(&app, &["30"]);

    publish(&app, &[20, 30, 10]);
    assert_eq!(interaction.invoke_type_select(1, "x".into()), 1);
    assert_selection(&app, &["30"]);
    assert!(interaction.invoke_reset_type_select());
    assert_eq!(interaction.invoke_type_select(1, "clip-20".into()), 0);
    assert_selection(&app, &["20"]);
    assert!(
        app.catalog_state()
            .get_playlist()
            .row_data(2)
            .unwrap()
            .playing
    );
    Ok(())
}
