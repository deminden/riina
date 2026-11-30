use super::{element_with_role, flush, player};
use i_slint_backend_testing::testing_backend::mock_elapsed_time;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use riina_ui::{
    CatalogRow, CatalogSelection, PlayerCatalogState, PlayerMenuActions, PlayerMusicModeState,
    PlayerSidebarActions, PlayerSidebarState, PlayerWindow, PlaylistDropHover,
    PlaylistDropViewport, PlaylistInteraction,
};
use slint::{
    ComponentHandle, LogicalPosition, Model, ModelRc, SharedString, VecModel,
    platform::{PointerEventButton, WindowEvent},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn advance_drag() {
    for _ in 0..12 {
        mock_elapsed_time(32);
    }
}

#[test]
fn sidebar_playlist_drag_scrolls_and_tracks_a_stationary_pointer_until_release() {
    exercise_drag(false);
}

#[test]
fn music_mode_playlist_drag_scrolls_and_tracks_a_stationary_pointer_until_release() {
    exercise_drag(true);
}

#[test]
fn sidebar_playlist_accessibility_can_select_without_playing_and_invoke_play() {
    exercise_accessible_playlist(false);
}

#[test]
fn music_mode_playlist_accessibility_can_select_without_playing_and_invoke_play() {
    exercise_accessible_playlist(true);
}

fn exercise_accessible_playlist(music_mode: bool) {
    let (app, rows) = playlist_player(music_mode);
    let actions = app.global::<PlayerSidebarActions>();
    let playback = Rc::new(RefCell::new(Vec::new()));
    let recorded = playback.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |kind, token| {
            recorded.borrow_mut().push((kind, token));
        });
    let updated = rows.clone();
    actions.on_select_playlist_row(move |index, extend, range| {
        assert_eq!(index, 1);
        assert!(!range);
        let Some(mut row) = updated.row_data(index as usize) else {
            return ModelRc::default();
        };
        assert_eq!(extend, row.selected);
        row.selected = !row.selected;
        let selection = if row.selected {
            vec![row.token.clone()]
        } else {
            Vec::new()
        };
        updated.set_row_data(index as usize, row);
        ModelRc::new(VecModel::from(selection))
    });
    let select = || {
        element_with_role(&app, "Playlist clip 1", AccessibleRole::ListItem)
            .invoke_accessible_default_action();
        flush();
    };
    select();
    assert!(rows.row_data(1).is_some_and(|row| row.selected));
    select();
    assert!(rows.row_data(1).is_some_and(|row| !row.selected));
    assert!(playback.borrow().is_empty());

    element_with_role(&app, "Play Playlist clip 1", AccessibleRole::Button)
        .invoke_accessible_default_action();
    flush();
    assert_eq!(playback.take(), [(CatalogSelection::Playlist, "1".into())]);
    assert_eq!(
        app.global::<PlaylistInteraction>()
            .get_focused_playlist_token(),
        "1"
    );
}

#[test]
fn playlist_title_tooltip_wraps_without_capturing_row_input() {
    let (app, rows) = playlist_player(false);
    let mut row = rows.row_data(0).unwrap();
    row.label = format!("Long filename {}.mkv", "unbroken".repeat(14)).into();
    rows.set_row_data(0, row);
    let selections = Rc::new(Cell::new(0));
    let observed = selections.clone();
    app.global::<PlayerSidebarActions>()
        .on_select_playlist_row(move |index, _, _| {
            assert_eq!(index, 0);
            observed.set(observed.get() + 1);
            ModelRc::new(VecModel::from(vec!["0".into()]))
        });
    let list = viewport(&app, false);
    let position = LogicalPosition::new(list.x + 36.0, list.y + 12.0);
    let popup = || ElementHandle::find_by_element_id(&app, "PlayerTooltip::label").next();
    app.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    assert!(popup().is_none());
    mock_elapsed_time(1000);
    flush();
    let label = popup().expect("The hovered playlist title did not show its tooltip");
    assert!(label.size().width <= 248.0);
    assert!(label.size().height > 36.0);
    assert!(label.absolute_position().x >= 0.0);
    let background = ElementHandle::find_by_element_id(&app, "ToolTipImpl::root")
        .next()
        .expect("The hovered title did not show a tooltip background");
    assert!(background.size().width >= label.size().width + 15.99);
    assert!(background.size().height >= label.size().height + 11.99);

    app.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    app.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
    assert_eq!(selections.get(), 1);
    app.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(list.x + 36.0, list.y + 52.0),
    });
    flush();
    assert!(popup().is_none());
}

fn playlist_player(music_mode: bool) -> (PlayerWindow, Rc<VecModel<CatalogRow>>) {
    let app = player(if music_mode { 0 } else { 4 });
    if music_mode {
        let music = app.global::<PlayerMusicModeState>();
        music.set_music_mode(true);
        music.set_music_mode_show_playlist(true);
    }
    let rows = Rc::new(VecModel::from(
        (0..70)
            .map(|index| CatalogRow {
                token: index.to_string().into(),
                label: format!("Playlist clip {index}").into(),
                ..Default::default()
            })
            .collect::<Vec<_>>(),
    ));
    app.global::<PlayerCatalogState>()
        .set_playlist(ModelRc::from(rows.clone()));
    flush();
    // Construct the conditional Music Mode view before reading its published viewport.
    assert!(
        ElementHandle::find_by_accessible_label(&app, "Playlist clip 0")
            .any(|row| row.size().height > 0.0)
    );
    flush();
    mock_elapsed_time(4);
    flush();
    (app, rows)
}

fn viewport(app: &PlayerWindow, music_mode: bool) -> PlaylistDropViewport {
    let sidebar = app.global::<PlayerSidebarState>();
    if music_mode {
        sidebar.get_music_list_drop_viewport()
    } else {
        sidebar.get_trailing_list_drop_viewport()
    }
}

fn exercise_drag(music_mode: bool) {
    let (app, rows) = playlist_player(music_mode);
    let actions = app.global::<PlayerSidebarActions>();
    let selections = Rc::new(Cell::new(0));
    let updates = selections.clone();
    actions.on_select_playlist_row(move |index, _, _| {
        updates.set(updates.get() + 1);
        let index = index as usize;
        let Some(mut row) = rows.row_data(index) else {
            return ModelRc::default();
        };
        row.selected = true;
        let token = row.token.clone();
        rows.set_row_data(index, row);
        ModelRc::new(VecModel::from(vec![token]))
    });
    let drops = Rc::new(RefCell::new(Vec::new()));
    let observed = drops.clone();
    actions.on_reorder_playlist(move |tokens, slot| {
        observed
            .borrow_mut()
            .push((tokens.iter().collect::<Vec<_>>(), slot));
    });
    let sidebar = app.global::<PlayerSidebarState>();
    let interaction = app.global::<PlaylistInteraction>();
    let viewport = || viewport(&app, music_mode);
    let list = viewport();
    assert!(list.width > 60.0 && list.height > 100.0, "{list:?}");
    let bottom = LogicalPosition::new(list.x + 30.0, list.y + list.height - 2.0);
    let top = LogicalPosition::new(list.x + 30.0, list.y + 2.0);
    let start = LogicalPosition::new(list.x + 30.0, list.y + 8.0);
    app.window().dispatch_event(WindowEvent::PointerPressed {
        position: start,
        button: PointerEventButton::Left,
    });
    app.window()
        .dispatch_event(WindowEvent::PointerMoved { position: bottom });
    flush();
    assert!(interaction.get_playlist_drag_active());
    let before_scroll = sidebar.get_playlist_reorder_slot();
    advance_drag();
    assert!(viewport().content_y < list.content_y - 93.0);
    let after_scroll = sidebar.get_playlist_reorder_slot();
    assert!(after_scroll > before_scroll);
    app.window().dispatch_event(WindowEvent::PointerReleased {
        position: bottom,
        button: PointerEventButton::Left,
    });
    flush();
    assert_eq!(selections.get(), 1);
    assert_eq!(
        drops.borrow().as_slice(),
        &[(vec![SharedString::from("0")], after_scroll)]
    );
    assert!(!interaction.get_playlist_drag_active());

    app.window().dispatch_event(WindowEvent::PointerPressed {
        position: LogicalPosition::new(top.x, top.y + 60.0),
        button: PointerEventButton::Left,
    });
    app.window()
        .dispatch_event(WindowEvent::PointerMoved { position: top });
    flush();
    let before_up = viewport().content_y;
    advance_drag();
    assert!(viewport().content_y > before_up);

    app.window().dispatch_event(WindowEvent::PointerExited);
    flush();
    let after_cancel = viewport().content_y;
    advance_drag();
    assert_eq!(viewport().content_y, after_cancel);
    assert!(!interaction.get_playlist_drag_active());
    assert_eq!(drops.borrow().len(), 1);
}

#[test]
fn external_drop_hover_scrolls_the_sidebar_and_clears_the_insertion_gap_on_exit() {
    exercise_external_hover(false);
}

#[test]
fn external_drop_hover_scrolls_music_mode_and_clears_the_insertion_gap_on_exit() {
    exercise_external_hover(true);
}

fn exercise_external_hover(music_mode: bool) {
    let (app, rows) = playlist_player(music_mode);
    let state = app.global::<PlayerSidebarState>();
    let interaction = app.global::<PlaylistInteraction>();
    let view = || viewport(&app, music_mode);
    let start = view();
    let hover = |y| {
        interaction.set_external_drop_hover(PlaylistDropHover {
            active: true,
            x: start.x + 30.0,
            y,
        });
        flush();
    };

    hover(start.y + start.height - 2.0);
    let before_scroll = state.get_playlist_insertion_slot();
    assert!(before_scroll >= 0);
    assert_eq!(state.get_playlist_reorder_slot(), -1);
    advance_drag();
    let after_scroll = state.get_playlist_insertion_slot();
    assert!(after_scroll > before_scroll);
    assert!(view().content_y < start.content_y);

    hover(start.y + 2.0);
    let before_up = view().content_y;
    mock_elapsed_time(32);
    assert!(view().content_y > before_up);
    interaction.set_external_drop_hover(PlaylistDropHover::default());
    flush();
    let after_exit = view().content_y;
    advance_drag();
    assert_eq!(view().content_y, after_exit);
    assert_eq!(state.get_playlist_insertion_slot(), -1);

    rows.set_vec(Vec::new());
    flush();
    hover(start.y + 2.0);
    assert_eq!(state.get_playlist_insertion_slot(), 0);
}
