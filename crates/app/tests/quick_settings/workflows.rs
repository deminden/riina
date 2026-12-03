use super::*;
use slint::{ComponentHandle, Model};
use std::{cell::Cell, time::Duration};

#[test]
fn interactive_editor_uses_the_full_view_and_owns_keys_and_wheel_input() {
    let app = player(0);
    let layout = app.global::<riina_ui::PlayerLayoutState>();
    layout.set_edge_to_edge_video(false);
    layout.set_docked_controls(true);
    app.set_show_player_title_row(true);
    flush();
    let docked_origin = app.get_video_origin_y();
    let docked_height = app.get_video_height();
    assert!(docked_origin > 0.0 && docked_height < app.get_window_height());

    let crop = app.global::<riina_ui::PlayerCropState>();
    let wheel_events = Rc::new(Cell::new(0));
    let observed = wheel_events.clone();
    app.global::<PlayerControlActions>()
        .on_scroll_action_request(move |_, _| {
            observed.set(observed.get() + 1);
            true
        });
    let decisions = Rc::new(RefCell::new(Vec::new()));
    let observed = decisions.clone();
    crop.on_finish_custom_crop(move |confirm| observed.borrow_mut().push(confirm));
    let wheel = || {
        app.window().dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(500.0, 200.0),
            delta_x: 0.0,
            delta_y: -60.0,
        });
    };

    crop.set_crop_delogo(true);
    crop.set_crop_editing(true);
    flush();
    assert_eq!(app.get_video_origin_y(), 0.0);
    assert_eq!(app.get_video_height(), app.get_window_height());
    assert_eq!(app.get_video_width(), app.get_window_width());
    wheel();
    key(&app, Key::Return);
    assert!(decisions.borrow().is_empty());
    key(&app, Key::Escape);
    assert_eq!(decisions.take(), [false]);

    crop.set_crop_ready(true);
    key(&app, Key::Return);
    assert!(decisions.borrow().is_empty());
    crop.set_crop_box_width(150.0);
    crop.set_crop_box_height(80.0);
    key(&app, Key::Return);
    assert_eq!(decisions.take(), [true]);
    wheel();
    assert_eq!(wheel_events.get(), 0);

    crop.set_crop_editing(false);
    flush();
    assert_eq!(app.get_video_origin_y(), docked_origin);
    assert_eq!(app.get_video_height(), docked_height);
    wheel();
    assert_eq!(wheel_events.get(), 1);
}

#[test]
fn system_media_wakes_on_playback_readiness_and_preference_changes() {
    let app = player(1);
    app.set_loaded(false);
    flush();
    let preferences = app.global::<riina_ui::PlayerPreferences>();
    let changes = Rc::new(Cell::new(0));
    let recorded = changes.clone();
    app.on_system_media_observation_changed(move || recorded.set(recorded.get() + 1));

    app.set_loaded(true);
    flush();
    assert_eq!(changes.get(), 1);

    preferences.set_key_binding_use_system_media_controls(false);
    flush();
    assert_eq!(changes.get(), 2);

    app.set_loaded(false);
    app.set_loaded(true);
    flush();
    assert_eq!(changes.get(), 2);

    preferences.set_key_binding_use_system_media_controls(true);
    flush();
    assert_eq!(changes.get(), 3);

    app.set_loaded(false);
    flush();
    assert_eq!(changes.get(), 4);
}

#[test]
fn audio_and_subtitle_actions_activate_on_first_click() {
    let app = player(1);
    let menu = app.global::<PlayerMenuActions>();
    let file_kind = Rc::new(Cell::new(None));
    let recorded = file_kind.clone();
    menu.on_browse_files(move |kind| recorded.set(Some(kind)));
    let searches = Rc::new(Cell::new(0));
    let recorded = searches.clone();
    menu.on_find_online_subtitles(move || recorded.set(recorded.get() + 1));

    field(&app, "Load external audio").mock_single_click(PointerEventButton::Left);
    assert_eq!(file_kind.get(), Some(1));
    switch(&app, 2);
    field(&app, "Search online subtitles").mock_single_click(PointerEventButton::Left);
    assert_eq!(searches.get(), 1);
    key(&app, Key::Return);
    assert_eq!(searches.get(), 2);
}

fn model() -> slint::ModelRc<CatalogRow> {
    playlist_model(3)
}

#[expect(
    clippy::panic,
    reason = "A missing playlist row must fail the widget test"
)]
pub(super) fn playlist_row(app: &PlayerWindow, label: &str) -> ElementHandle {
    ElementHandle::find_by_accessible_label(app, label)
        .find(|element| {
            element.accessible_role() == Some(i_slint_backend_testing::AccessibleRole::ListItem)
        })
        .unwrap_or_else(|| panic!("Missing playlist row: {label}"))
}

pub(super) fn playlist_model(count: usize) -> slint::ModelRc<CatalogRow> {
    slint::ModelRc::new(slint::VecModel::from(
        (0..count)
            .map(|index| CatalogRow {
                token: (index + 1).to_string().into(),
                label: format!("Clip {index}").into(),
                selected: index == 0,
                playing: index == 0,
                ..Default::default()
            })
            .collect::<Vec<_>>(),
    ))
}

pub(super) fn switch(app: &PlayerWindow, pane: i32) {
    app.global::<riina_ui::PlayerSidebarState>()
        .set_sidebar(pane);
    flush();
    // Headless components are instantiated lazily. Materialize a recreated
    // scrolling body before advancing its deferred-restore timer.
    if pane != 0 && pane != 5 {
        let _ = page_y(app);
    }
    flush();
    i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
    flush();
}

fn scroll(app: &PlayerWindow, delta: f32) {
    app.window().dispatch_event(WindowEvent::PointerScrolled {
        position: LogicalPosition::new(950.0, 200.0),
        delta_x: 0.0,
        delta_y: delta,
    });
    flush();
    let _ = page_y(app);
    i_slint_backend_testing::testing_backend::mock_elapsed_time(500);
    flush();
}

#[expect(
    clippy::expect_used,
    reason = "A missing scroll page must fail the widget test"
)]
fn page_y(app: &PlayerWindow) -> f32 {
    // The page body remains visible when the first card scrolls out of view.
    ElementHandle::find_by_element_id(app, "PlayerWindow::sidebar-page")
        .next()
        .expect("Visible sidebar page")
        .absolute_position()
        .y
}

#[test]
fn settings_pages_keep_independent_scroll_positions() {
    let app = player(6);
    app.window().set_size(LogicalSize::new(1000.0, 320.0));
    app.global::<riina_ui::PlaybackVideoState>()
        .set_video_tracks(model());
    app.global::<riina_ui::PlaybackAudioState>()
        .set_audio_tracks(model());
    app.global::<riina_ui::PlaybackSubtitleState>()
        .set_subtitle_tracks(model());
    app.global::<riina_ui::PlaybackSubtitleState>()
        .set_secondary_subtitle_tracks(model());
    i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
    flush();
    let top = page_y(&app);
    // Distinct, valid offsets test pane ownership without elastic overscroll.
    scroll(&app, -150.0);
    let video = page_y(&app);
    assert!(video < top - 40.0);
    switch(&app, 2);
    assert!(
        page_y(&app) > 30.0,
        "Subtitles must not inherit Video's scroll offset"
    );
    switch(&app, 1);
    let audio_top = page_y(&app);
    assert!((audio_top - top).abs() < 1.0);
    scroll(&app, -100.0);
    let audio = page_y(&app);
    assert!(audio < audio_top - 40.0);
    switch(&app, 6);
    assert!(
        (page_y(&app) - video).abs() < 1.0,
        "restored={} expected={video}, audio={audio}, top={top}",
        page_y(&app)
    );
    switch(&app, 1);
    assert!((page_y(&app) - audio).abs() < 1.0);
    switch(&app, 5);
    switch(&app, 1);
    assert!(
        (page_y(&app) - audio).abs() < 1.0,
        "Layout must not destroy the other panes' saved positions: restored={} expected={audio}",
        page_y(&app)
    );
}

#[test]
fn playlist_rows_and_six_footer_actions_fit_normal_and_narrow_sidebars() {
    let app = player(4);
    app.global::<riina_ui::PlayerCatalogState>()
        .set_playlist(model());
    for width in [1000.0, 285.0] {
        app.window().set_size(LogicalSize::new(width, 700.0));
        for dark in [false, true] {
            app.global::<riina_ui::PlayerAppearance>()
                .set_dark_theme(dark);
            flush();
            for index in 0..3 {
                let row = playlist_row(&app, &format!("Clip {index}"));
                assert!(
                    row.size().width >= 180.0,
                    "Playlist rows must not collapse to zero width"
                );
                assert!(row.absolute_position().x + row.size().width <= width);
            }
            let playlist = element_with_role(&app, "Playlist", AccessibleRole::Tab);
            let chapters = element_with_role(&app, "Chapters", AccessibleRole::Tab);
            assert!(playlist.size().width >= 76.0 && chapters.size().width >= 76.0);
            assert!(
                playlist.absolute_position().x + playlist.size().width
                    <= chapters.absolute_position().x
            );
            let mut right = 0.0;
            for label in [
                "Cycle repeat: Off",
                "Shuffle playlist",
                "Sort playlist",
                "Add to playlist",
                "Remove selected playlist entries",
                "Clear playlist except current file",
            ] {
                let action = button(&app, label);
                let x = action.absolute_position().x;
                assert!(
                    x >= right && x + action.size().width <= width,
                    "Footer overlap or clipping: {label} at {width}"
                );
                right = x + action.size().width;
            }
        }
    }
}

#[test]
fn playlist_footer_anchors_add_and_sort_in_both_surfaces() {
    use riina_ui::PlaylistFooterMenu;

    let app = player(4);
    app.global::<PlayerCatalogState>().set_playlist(model());
    let requested = Rc::new(RefCell::new(Vec::new()));
    let player_keys = Rc::new(Cell::new(0));
    let recorded = player_keys.clone();
    app.global::<PlayerControlActions>()
        .on_dispatch_key_binding(move |_, _, _, _, _, _| {
            recorded.set(recorded.get() + 1);
            true
        });
    let observe = requested.clone();
    app.global::<PlaylistInteraction>()
        .on_request_playlist_footer_menu(move |origin, menu, x, y| {
            observe.borrow_mut().push((origin, menu, x, y));
        });
    for origin in [PlaylistMenuOrigin::Sidebar, PlaylistMenuOrigin::MusicMode] {
        if origin == PlaylistMenuOrigin::MusicMode {
            app.window().set_size(LogicalSize::new(300.0, 480.0));
            app.global::<PlayerSidebarState>().set_sidebar(0);
            let music = app.global::<PlayerMusicModeState>();
            music.set_music_mode(true);
            music.set_music_mode_show_playlist(true);
        }
        flush();
        for (label, menu) in [
            ("Sort playlist", PlaylistFooterMenu::Sort),
            ("Add to playlist", PlaylistFooterMenu::Add),
        ] {
            let tool = button(&app, label);
            let position = tool.absolute_position();
            let bottom = position.y + tool.size().height;
            tool.mock_single_click(PointerEventButton::Left);
            flush();
            assert_eq!(
                requested.borrow_mut().pop(),
                Some((origin, menu, position.x, bottom))
            );
            let text: slint::SharedString = Key::Return.into();
            app.window()
                .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            app.invoke_focus_player();
            app.window()
                .dispatch_event(WindowEvent::KeyPressRepeated { text: text.clone() });
            app.window()
                .dispatch_event(WindowEvent::KeyReleased { text });
            flush();
            assert_eq!(
                requested.borrow().as_slice(),
                &[(origin, menu, position.x, bottom)]
            );
            requested.borrow_mut().clear();
        }
    }
    assert!(requested.borrow().is_empty());
    assert_eq!(player_keys.get(), 0);
    app.global::<riina_ui::PlayerDialogState>()
        .set_url_dialog_visible(true);
    flush();
    let add = button(&app, "Add");
    assert!(add.absolute_position().x >= 0.0);
    assert!(add.absolute_position().x + add.size().width <= 300.0);
    let url = field(&app, "Media URL");
    assert!(url.absolute_position().x >= 0.0);
    assert!(url.absolute_position().x + url.size().width <= 300.0);
}

#[test]
fn playlist_context_requests_keep_row_and_blank_targets_in_both_surfaces() {
    let app = player(4);
    app.global::<PlayerCatalogState>().set_playlist(model());
    let requested = Rc::new(RefCell::new(Vec::new()));
    let observe = requested.clone();
    app.global::<PlaylistInteraction>()
        .on_request_playlist_menu(move |origin, token, x, y| {
            observe.borrow_mut().push((origin, token, x, y));
        });
    flush();
    let music = app.global::<PlayerMusicModeState>();
    let mut expected = Vec::new();
    for origin in [PlaylistMenuOrigin::Sidebar, PlaylistMenuOrigin::MusicMode] {
        if origin == PlaylistMenuOrigin::MusicMode {
            app.global::<PlayerSidebarState>().set_sidebar(0);
            music.set_music_mode(true);
            music.set_music_mode_show_playlist(true);
        }
        flush();
        let row = playlist_row(&app, "Clip 1").absolute_position();
        let last = playlist_row(&app, "Clip 2");
        let blank_y = last.absolute_position().y + last.size().height + 12.0;
        let row_position = LogicalPosition::new(row.x + 12.0, row.y + 10.0);
        let blank_position = LogicalPosition::new(row.x + 12.0, blank_y);
        for (position, button) in [
            (row_position, PointerEventButton::Left),
            (row_position, PointerEventButton::Right),
            (blank_position, PointerEventButton::Right),
        ] {
            app.window()
                .dispatch_event(WindowEvent::PointerPressed { position, button });
            app.window()
                .dispatch_event(WindowEvent::PointerReleased { position, button });
            flush();
        }
        expected.extend([
            (origin, "2".into(), row_position.x, row_position.y),
            (origin, "".into(), blank_position.x, blank_position.y),
        ]);
    }
    assert_eq!(*requested.borrow(), expected);
}

#[test]
fn playlist_drop_target_tracks_visible_rows_and_scroll_position() {
    let app = player(4);
    app.window().set_size(LogicalSize::new(1000.0, 320.0));
    app.global::<PlayerCatalogState>()
        .set_playlist(slint::ModelRc::new(slint::VecModel::from(
            (0..30)
                .map(|index| CatalogRow {
                    token: index.to_string().into(),
                    label: format!("Clip {index}").into(),
                    ..Default::default()
                })
                .collect::<Vec<_>>(),
        )));
    let sidebar = app.global::<PlayerSidebarState>();
    flush();
    i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
    flush();
    let first_row = playlist_row(&app, "Clip 0");
    let first = first_row.absolute_position();
    let x = first.x + 8.0;
    let y = first.y + 5.0;
    assert_eq!(sidebar.invoke_playlist_drop_slot(x, y), 0);
    assert_eq!(sidebar.invoke_playlist_drop_slot(x, first.y + 29.0), 1);
    assert_eq!(sidebar.invoke_playlist_drop_slot(x, first.y - 4.0), -1);
    assert_eq!(sidebar.invoke_playlist_drop_slot(first.x - 4.0, y), -1);

    let top = page_y(&app);
    scroll(&app, -160.0);
    assert!(page_y(&app) < top - 30.0);
    assert!(sidebar.invoke_playlist_drop_slot(x, y) > 0);
    sidebar.set_sidebar(0);
    flush();
    assert_eq!(sidebar.invoke_playlist_drop_slot(x, y), -1);
    sidebar.set_playlist_scroll_row(0.0);
    sidebar.set_leading_sidebar(4);
    flush();
    let left_row = playlist_row(&app, "Clip 0");
    flush();
    let left = left_row.absolute_position();
    assert_eq!(
        sidebar.invoke_playlist_drop_slot(left.x + 8.0, left.y + 5.0),
        0
    );
    assert_eq!(sidebar.invoke_playlist_drop_slot(x, y), -1);
}

#[test]
fn playlist_keyboard_selection_moves_focus_and_opens_the_selected_token() {
    let app = player(4);
    app.global::<riina_ui::PlayerCatalogState>()
        .set_playlist(model());
    app.global::<riina_ui::PlayerSidebarActions>()
        .on_select_playlist_row(|index, _, _| {
            slint::ModelRc::new(slint::VecModel::from(vec![(index + 1).to_string().into()]))
        });
    let opened = Rc::new(RefCell::new(Vec::new()));
    let observed = opened.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |kind, token| observed.borrow_mut().push((kind, token.to_string())));
    flush();

    focus(&app, &playlist_row(&app, "Clip 0"));
    key(&app, Key::DownArrow);
    assert_eq!(
        app.global::<riina_ui::PlaylistInteraction>()
            .get_selected_playlist_tokens()
            .row_data(0)
            .unwrap(),
        "2"
    );
    key(&app, Key::Return);
    assert_eq!(
        opened.borrow().as_slice(),
        &[(CatalogSelection::Playlist, String::from("2"))]
    );
    assert!(
        app.global::<riina_ui::PlaylistInteraction>()
            .get_selected_playlist_tokens()
            .row_count()
            == 0
    );
}

#[test]
fn playlist_focus_tracks_its_row_index_after_an_insertion() {
    let app = player(4);
    let rows = Rc::new(slint::VecModel::from(model().iter().collect::<Vec<_>>()));
    app.global::<PlayerCatalogState>()
        .set_playlist(rows.clone().into());
    app.global::<PlayerSidebarActions>()
        .on_select_playlist_row(|index, _, _| {
            let token = if index == 1 { "1" } else { "unexpected" };
            slint::ModelRc::new(slint::VecModel::from(vec![token.into()]))
        });
    switch(&app, 4);
    focus(&app, &playlist_row(&app, "Clip 1"));
    let interaction = app.global::<riina_ui::PlaylistInteraction>();
    assert_eq!(interaction.get_focused_playlist_token(), "2");
    rows.insert(
        0,
        CatalogRow {
            token: "99".into(),
            label: "Inserted clip".into(),
            ..Default::default()
        },
    );
    flush();
    playlist_row(&app, "Inserted clip");
    flush();
    key(&app, Key::UpArrow);
    assert_eq!(
        interaction
            .get_selected_playlist_tokens()
            .row_data(0)
            .unwrap(),
        "1"
    );
    assert_eq!(interaction.get_focused_playlist_token(), "1");
}

#[test]
fn releasing_shift_before_f10_keeps_the_playlist_menu_route() {
    let app = player(4);
    app.set_native_video(true);
    app.global::<PlayerCatalogState>().set_playlist(model());
    let shortcuts = Rc::new(Cell::new(0));
    let reported = shortcuts.clone();
    app.global::<PlayerControlActions>()
        .on_open_application_menu(move || reported.set(reported.get() + 1));
    let contexts = Rc::new(RefCell::new(Vec::new()));
    let reported = contexts.clone();
    app.global::<PlaylistInteraction>()
        .on_request_playlist_menu(move |origin, token, _, _| {
            reported.borrow_mut().push((origin, token))
        });
    flush();
    focus(&app, &playlist_row(&app, "Clip 0"));
    let f10: slint::SharedString = Key::F10.into();
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Shift.into(),
    });
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: f10.clone() });
    app.window()
        .dispatch_event(WindowEvent::KeyPressRepeated { text: f10.clone() });
    app.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Shift.into(),
    });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text: f10 });
    flush();
    assert_eq!(
        contexts.borrow().as_slice(),
        &[(PlaylistMenuOrigin::Sidebar, "1".into())]
    );
    assert_eq!(shortcuts.get(), 0);
    key(&app, Key::F10);
    assert_eq!(shortcuts.get(), 1);
}

#[test]
fn playlist_navigation_takes_precedence_over_the_same_player_menu_shortcut() {
    let app = player(4);
    app.global::<PlayerCatalogState>().set_playlist(model());
    let mut shortcuts = vec![MenuShortcutRow::default(); 35];
    shortcuts[34].shortcut = slint::Keys::from_parts(["DownArrow"]).unwrap();
    app.set_menu_shortcuts(slint::ModelRc::new(slint::VecModel::from(shortcuts)));
    let adjustments = Rc::new(Cell::new(0.0));
    let recorded = adjustments.clone();
    app.global::<PlayerMenuActions>()
        .on_adjust_volume(move |delta| recorded.set(recorded.get() + delta));
    let recorded = adjustments.clone();
    app.global::<PlayerControlActions>()
        .on_dispatch_key_binding(move |text, control, alt, shift, meta, _| {
            let down: slint::SharedString = Key::DownArrow.into();
            if text == down && !control && !alt && !shift && !meta {
                recorded.set(recorded.get() - 5.0);
                return true;
            }
            false
        });
    switch(&app, 4);
    focus(&app, &playlist_row(&app, "Clip 0"));
    key(&app, Key::DownArrow);
    assert_eq!(adjustments.get(), 0.0);
    assert_eq!(
        app.global::<riina_ui::PlaylistInteraction>()
            .get_focused_playlist_token(),
        "2"
    );
    app.global::<PlayerSidebarState>().set_sidebar(0);
    app.invoke_focus_player();
    flush();
    key(&app, Key::DownArrow);
    assert_eq!(adjustments.get(), -5.0);
}

#[test]
fn playlist_keyboard_reveals_rows_and_extends_selection_in_both_surfaces() {
    let app = player(4);
    app.window().set_size(LogicalSize::new(1000.0, 460.0));
    app.global::<PlayerCatalogState>()
        .set_playlist(playlist_model(30));
    let selection = Rc::new(RefCell::new(Vec::new()));
    let observed = selection.clone();
    app.global::<PlayerSidebarActions>()
        .on_select_playlist_row(move |index, _, range| {
            observed.borrow_mut().push((index, range));
            slint::ModelRc::new(slint::VecModel::from(vec![(index + 1).to_string().into()]))
        });
    let opened = Rc::new(RefCell::new(Vec::new()));
    let observed = opened.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |_, token| observed.borrow_mut().push(token.to_string()));
    let edits = Rc::new(RefCell::new(Vec::new()));
    let observed = edits.clone();
    let interaction = app.global::<riina_ui::PlaylistInteraction>();
    interaction.on_edit(move |action, apply| {
        observed.borrow_mut().push((action, apply));
        true
    });
    interaction.on_type_select(|_, text| if text == "z" { 29 } else { -1 });
    switch(&app, 4);
    for music_mode in [false, true] {
        if music_mode {
            let sidebar = app.global::<PlayerSidebarState>();
            let top_row = sidebar.get_playlist_scroll_row();
            assert_eq!(sidebar.get_playlist_row_stride(), 31.0);
            switch(&app, 0);
            let music = app.global::<PlayerMusicModeState>();
            music.set_music_mode(true);
            music.set_music_mode_artwork_height(70.0);
            music.set_music_mode_show_playlist(true);
            flush();
            let _ = ElementHandle::find_by_accessible_label(&app, "Playlist").count();
            i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
            flush();
            assert!(top_row < -8.0);
            assert_eq!(sidebar.get_playlist_row_stride(), 39.0);
            let realized = sidebar.get_music_list_drop_viewport().content_y;
            assert!((realized - top_row * 39.0).abs() < 1.0);
            let visible_index = (-top_row).ceil() as usize + 1;
            let near_end = playlist_row(&app, &format!("Clip {visible_index}"));
            focus(&app, &near_end);
            key(&app, Key::Home);
        }
        let first = playlist_row(&app, "Clip 0");
        focus(&app, &first);
        assert_eq!(interaction.get_focused_playlist_token(), "1");
        key(&app, "z");
        assert_eq!(interaction.get_focused_playlist_token(), "30");
        assert_eq!(opened.borrow().len(), usize::from(music_mode));
        key(&app, Key::Home);
        app.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Control.into(),
        });
        key(&app, "a");
        key(&app, "c");
        key(&app, "x");
        key(&app, "v");
        app.window().dispatch_event(WindowEvent::KeyReleased {
            text: Key::Control.into(),
        });
        key(&app, Key::Delete);
        app.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Shift.into(),
        });
        key(&app, Key::End);
        app.window().dispatch_event(WindowEvent::KeyReleased {
            text: Key::Shift.into(),
        });
        assert_eq!(selection.borrow().last(), Some(&(29, true)));
        let sidebar = app.global::<PlayerSidebarState>();
        let viewport = if music_mode {
            sidebar.get_music_list_drop_viewport()
        } else {
            sidebar.get_trailing_list_drop_viewport()
        };
        assert!(viewport.content_y < -250.0);
        let last = playlist_row(&app, "Clip 29");
        assert!(last.absolute_position().y >= viewport.y);
        assert!(last.absolute_position().y + last.size().height <= viewport.y + viewport.height);
        key(&app, Key::PageUp);
        assert!(
            selection
                .borrow()
                .last()
                .is_some_and(|(index, range)| *index < 29 && !range)
        );
        key(&app, Key::End);
        key(&app, Key::Return);
    }
    assert_eq!(opened.borrow().as_slice(), ["30", "30"]);
    let expected = [
        riina_ui::PlaylistEdit::SelectAll,
        riina_ui::PlaylistEdit::Copy,
        riina_ui::PlaylistEdit::Cut,
        riina_ui::PlaylistEdit::Paste,
        riina_ui::PlaylistEdit::Remove,
    ];
    assert!(
        edits.borrow().iter().copied().eq(expected
            .into_iter()
            .chain(expected)
            .map(|action| (action, true)))
    );
}

#[test]
fn chapter_rows_keep_focus_between_modes_and_clear_selection_on_activation() {
    let app = player(3);
    app.window().set_size(LogicalSize::new(1000.0, 460.0));
    app.global::<PlayerCatalogState>()
        .set_chapters(slint::ModelRc::new(slint::VecModel::from(
            (0..24)
                .map(|index| CatalogRow {
                    token: index.to_string().into(),
                    label: format!("Chapter {index}").into(),
                    detail: format!("{index}:00 → End").into(),
                    selected: index == 0,
                    ..Default::default()
                })
                .collect::<Vec<_>>(),
        )));
    let jumps = Rc::new(RefCell::new(Vec::new()));
    let observed = jumps.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |kind, token| {
            assert_eq!(kind, CatalogSelection::Chapter);
            observed.borrow_mut().push(token.to_string());
        });
    let sidebar = app.global::<PlayerSidebarState>();
    sidebar.set_playlist_at_leading(false);
    switch(&app, 3);
    let chapter_row =
        |index| element_with_role(&app, &format!("Chapter {index}"), AccessibleRole::ListItem);
    focus(&app, &chapter_row(0));
    key(&app, Key::End);
    assert!(jumps.borrow().is_empty());
    assert_eq!(sidebar.get_chapter_cursor(), 23);
    let offset = sidebar.get_chapters_scroll_y();
    assert!(offset < -250.0);
    key(&app, Key::Return);
    assert_eq!(jumps.borrow().as_slice(), ["23"]);
    assert_eq!(sidebar.get_chapter_cursor(), -1);
    assert_eq!(sidebar.get_chapter_focus(), 23);

    sidebar.set_remembered_playlist_pane(3);
    let music = app.global::<PlayerMusicModeState>();
    music.set_music_mode(true);
    music.set_music_mode_artwork_height(70.0);
    music.set_music_mode_show_playlist(true);
    flush();
    let chapters_tab = || element_with_role(&app, "Chapters", AccessibleRole::Tab);
    let _ = chapters_tab();
    i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
    flush();
    assert_eq!(sidebar.get_chapter_cursor(), -1);
    assert_eq!(sidebar.get_chapter_focus(), 23);
    assert_eq!(sidebar.get_chapters_scroll_y(), offset);
    assert_eq!(chapters_tab().accessible_item_selected(), Some(true));
    let visible_index = (-offset / 40.0).ceil() as usize + 1;
    let near_end = chapter_row(visible_index);
    let position = near_end.absolute_position();
    let tabs = chapters_tab();
    let rows_top = tabs.absolute_position().y + tabs.size().height + 2.0;
    let expected_y = rows_top + visible_index as f32 * 40.0 + offset;
    assert!((position.y - expected_y).abs() <= 1.0);
    assert!(position.y + near_end.size().height <= 460.0);
    assert_eq!(
        sidebar.invoke_playlist_drop_slot(position.x + 5.0, position.y + 5.0),
        -1
    );
    focus(&app, &near_end);
    key(&app, Key::PageUp);
    assert!(sidebar.get_chapter_cursor() < 23);
    assert_eq!(jumps.borrow().as_slice(), ["23"]);
    key(&app, Key::Return);
    assert_eq!(jumps.borrow().len(), 2);
    assert_eq!(sidebar.get_chapter_cursor(), -1);
}

#[test]
fn compact_catalog_expands_below_the_controls_during_and_after_resize() {
    let app = player(0);
    let music = app.global::<PlayerMusicModeState>();
    music.set_music_mode(true);
    music.set_music_mode_show_album_art(false);
    app.set_paused(true);
    app.window().set_size(LogicalSize::new(300.0, 72.0));
    flush();
    let control_top = button(&app, "Play").absolute_position().y;

    // The native gesture can reveal the body before it changes the selected tab's
    // visibility. The transport stays at the same height while the panel grows.
    music.set_music_mode_live_catalog_height(245.0);
    app.window().set_size(LogicalSize::new(300.0, 317.0));
    flush();
    assert_eq!(button(&app, "Play").absolute_position().y, control_top);
    let chapters_tab = || element_with_role(&app, "Chapters", AccessibleRole::Tab);
    let tab = chapters_tab();
    assert!(tab.absolute_position().y >= 72.0);
    assert!(!music.get_music_mode_show_playlist());

    music.set_music_mode_catalog_height(245.0);
    music.set_music_mode_show_playlist(true);
    music.set_music_mode_live_catalog_height(-1.0);
    flush();
    assert_eq!(button(&app, "Play").absolute_position().y, control_top);
    assert_eq!(music.invoke_displayed_catalog_height(317.0), 245.0);
    assert!(chapters_tab().absolute_position().y >= 72.0);

    app.window().set_size(LogicalSize::new(300.0, 200.0));
    flush();
    assert_eq!(button(&app, "Play").absolute_position().y, control_top);
    assert_eq!(music.get_music_mode_catalog_height(), 245.0);
    assert_eq!(music.invoke_displayed_catalog_height(200.0), 128.0);
    let tab = chapters_tab();
    let top = tab.absolute_position().y;
    assert!(top >= 72.0 && top + tab.size().height <= 200.0);

    music.set_music_mode_artwork_height(169.0);
    music.set_music_mode_show_album_art(true);
    app.window().set_size(LogicalSize::new(300.0, 450.0));
    flush();
    assert_eq!(app.get_video_height(), 169.0);
    assert_eq!(music.invoke_displayed_catalog_height(450.0), 191.0);
    assert_eq!(music.get_music_mode_catalog_height(), 245.0);
    assert!(button(&app, "Play").absolute_position().y >= 169.0);
    let tab = chapters_tab();
    let top = tab.absolute_position().y;
    assert!(top >= 259.0 && top + tab.size().height <= 450.0);
}

#[test]
fn main_title_and_controller_keep_wheel_input_off_the_video() {
    let app = player(0);
    app.set_show_player_title_row(true);
    let controls = app.global::<PlayerControlsState>();
    controls.set_controls_visible(true);
    controls.set_controls_rendered(true);
    let timeline = app.global::<PlaybackTimelineState>();
    timeline.set_seekable(true);
    timeline.set_duration(75.0);
    flush();

    let generic = Rc::new(Cell::new(0));
    let seeks = Rc::new(Cell::new(0));
    let actions = app.global::<PlayerControlActions>();
    let observed = generic.clone();
    actions.on_scroll_action_request(move |_, _| {
        observed.set(observed.get() + 1);
        true
    });
    let observed = seeks.clone();
    actions.on_seek_scroll_action_request(move |_, _| {
        observed.set(observed.get() + 1);
        true
    });
    let slider = field(&app, "Playback position");
    let play = button(&app, "Play");
    let center = |element: &ElementHandle| {
        let position = element.absolute_position();
        let size = element.size();
        LogicalPosition::new(
            position.x + size.width / 2.0,
            position.y + size.height / 2.0,
        )
    };
    let wheel = |position| {
        app.window().dispatch_event(WindowEvent::PointerScrolled {
            position,
            delta_x: 0.0,
            delta_y: -16.0,
        });
        flush();
    };

    wheel(LogicalPosition::new(500.0, 16.0));
    wheel(center(&play));
    assert_eq!(generic.get(), 0);
    assert_eq!(seeks.get(), 0);
    wheel(center(&slider));
    assert_eq!(seeks.get(), 1);
    assert_eq!(generic.get(), 0);
    app.global::<PlayerPreferences>()
        .set_control_disable_play_slider_scrolling(true);
    wheel(center(&slider));
    assert_eq!(seeks.get(), 1);
    assert_eq!(generic.get(), 0);
    wheel(LogicalPosition::new(500.0, 200.0));
    assert_eq!(generic.get(), 1);
}

#[test]
fn compact_timeline_survives_idle_and_keeps_wheel_input_with_its_surface() {
    let app = player(0);
    app.set_player_menu_labels(slint::ModelRc::new(slint::VecModel::from(vec![
        "File".into(),
        "Playback".into(),
    ])));
    let music = app.global::<PlayerMusicModeState>();
    music.set_music_mode(true);
    music.set_music_mode_show_album_art(false);
    music.set_music_mode_show_playlist(true);
    app.set_paused(true);
    app.window().set_size(LogicalSize::new(300.0, 372.0));
    let controls = app.global::<PlayerControlsState>();
    controls.set_controls_visible(false);
    controls.set_controls_rendered(false);
    let timeline = app.global::<PlaybackTimelineState>();
    timeline.set_seekable(true);
    timeline.set_duration(75.0);
    flush();
    assert!(!app.get_compact_menu_visible());
    assert_eq!(app.get_window_height(), 372.0);
    let seek = field(&app, "Playback position");
    let seek_y = seek.absolute_position().y + seek.size().height / 2.0;
    assert!((seek_y - 55.0).abs() < 2.0);
    let generic_wheels = Rc::new(Cell::new(0));
    let observe = generic_wheels.clone();
    let actions = app.global::<PlayerControlActions>();
    actions.on_scroll_action_request(move |_, _| {
        observe.set(observe.get() + 1);
        true
    });
    let seeks = Rc::new(Cell::new(0));
    let observe = seeks.clone();
    actions.on_seek_scroll_action_request(move |_, _| {
        observe.set(observe.get() + 1);
        true
    });
    let wheel = |y| {
        app.window().dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(150.0, y),
            delta_x: 0.0,
            delta_y: -16.0,
        });
        flush();
    };
    wheel(42.0);
    wheel(160.0);
    assert_eq!(generic_wheels.get(), 0);
    wheel(seek_y);
    assert_eq!(seeks.get(), 1);
    app.global::<PlayerPreferences>()
        .set_control_disable_play_slider_scrolling(true);
    wheel(seek_y);
    assert_eq!(seeks.get(), 1);
    assert_eq!(generic_wheels.get(), 0);
    let pauses = Rc::new(Cell::new(0));
    let observe = pauses.clone();
    app.global::<PlayerMenuActions>()
        .on_toggle_pause(move || observe.set(observe.get() + 1));
    focus(&app, &button(&app, "Play"));
    assert_eq!(
        pauses.get(),
        1,
        "the first click reveals and activates transport"
    );
}

#[test]
fn compact_volume_keeps_the_mute_button_in_place_and_expires_wheel_feedback() {
    use riina_ui::MusicModeVolumePanel;

    let app = player(0);
    let music = app.global::<PlayerMusicModeState>();
    music.set_music_mode(true);
    music.set_music_mode_show_album_art(false);
    app.window().set_size(LogicalSize::new(300.0, 72.0));
    let timeline = app.global::<PlaybackTimelineState>();
    timeline.set_seekable(true);
    timeline.set_duration(75.0);
    app.global::<PlayerPreferences>().set_osd_timeout_secs(0.2);
    flush();

    let mutes = Rc::new(Cell::new(0));
    let observe = mutes.clone();
    app.global::<PlayerMenuActions>()
        .on_toggle_mute(move || observe.set(observe.get() + 1));
    let volume = button(&app, "Volume");
    let x = volume.absolute_position().x;
    volume.mock_single_click(PointerEventButton::Left);
    flush();
    assert_eq!(
        music.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Manual
    );
    assert_eq!(mutes.get(), 0);
    let mute = button(&app, "Mute");
    assert_eq!(mute.absolute_position().x, x);
    let slider = field(&app, "Volume");
    assert_eq!(slider.size().width, 100.0);
    let seek = field(&app, "Playback position");
    assert!(slider.absolute_position().y + slider.size().height <= seek.absolute_position().y);
    mute.mock_single_click(PointerEventButton::Left);
    flush();
    assert_eq!(mutes.get(), 1);
    app.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(280.0, 60.0),
    });
    flush();
    assert_eq!(
        music.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Closed
    );

    music.set_music_mode_volume_panel(MusicModeVolumePanel::Wheel);
    music.set_music_mode_wheel_volume_revision(1);
    flush();
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(150));
    music.set_music_mode_wheel_volume_revision(2);
    flush();
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(150));
    assert_eq!(
        music.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Wheel
    );
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(51));
    assert_eq!(
        music.get_music_mode_volume_panel(),
        MusicModeVolumePanel::Closed
    );
}

#[test]
fn quick_settings_tab_reveals_equalizer_and_restores_its_scroll_position() {
    let app = player(1);
    app.window().set_size(LogicalSize::new(1000.0, 290.0));
    app.global::<PlaybackAudioState>().set_audio_tracks(model());
    switch(&app, 1);
    let initial_y = page_y(&app);
    focus(&app, &field(&app, "Audio tracks"));
    for _ in 0..5 {
        key(&app, Key::Tab);
    }
    let revealed_y = page_y(&app);
    assert!(revealed_y < initial_y - 60.0);
    let first_band = field(&app, "32 Hz equalizer gain");
    assert!(first_band.absolute_position().y + first_band.size().height <= 290.0);
    switch(&app, 6);
    switch(&app, 1);
    assert!((page_y(&app) - revealed_y).abs() < 1.0);
}

#[test]
fn paused_catalog_returns_to_video_and_replays_geometry_after_restoration() {
    let app = player(0);
    let events = Rc::new(RefCell::new(Vec::new()));
    let seen = events.clone();
    app.on_music_mode_changed(move || seen.borrow_mut().push("presentation"));
    let seen = events.clone();
    app.on_resize_window_for_media(move || seen.borrow_mut().push("resize"));
    let mode = automatic_music_mode::Controller::install(&app, true);
    let mut playback = riina_core::Playback {
        generation: 1,
        phase: riina_core::Phase::Paused,
        tracks: vec![serde_json::from_value(serde_json::json!({"id":1,"type":"audio"})).unwrap()]
            .into(),
        ..Default::default()
    };
    mode.observe(&playback);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(301));
    let music = app.global::<PlayerMusicModeState>();
    assert!(music.get_music_mode());
    assert_eq!(events.take(), ["presentation"]);

    playback.generation = 2;
    playback.tracks =
        vec![serde_json::from_value(serde_json::json!({"id":2,"type":"video"})).unwrap()].into();
    mode.observe(&playback);
    app.set_video_window_width(640.0);
    app.set_video_window_height(360.0);
    app.invoke_request_media_window_resize(true);
    assert!(events.borrow().is_empty());
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(301));
    assert!(!music.get_music_mode());
    assert_eq!(events.take(), ["presentation"]);
    app.invoke_request_media_window_resize(true);
    assert!(events.borrow().is_empty());
    app.invoke_main_window_restored();
    assert_eq!(events.take(), ["resize"]);
    app.invoke_main_window_restored();
    assert!(events.borrow().is_empty());

    mode.toggle_manually(&app);
    flush();
    assert!(music.get_music_mode());
    assert_eq!(events.take(), ["presentation"]);
    app.invoke_request_media_window_resize(true);
    app.invoke_cancel_media_window_resize();
    mode.toggle_manually(&app);
    flush();
    assert_eq!(events.take(), ["presentation"]);
    app.invoke_main_window_restored();
    assert!(events.borrow().is_empty());
}

#[test]
fn music_window_buttons_do_not_cover_transport_or_timeline() {
    let app = player(0);
    app.global::<riina_ui::PlayerMusicModeState>()
        .set_music_mode(true);
    app.global::<riina_ui::PlayerControlsState>()
        .set_controls_visible(true);
    app.global::<riina_ui::PlaybackTimelineState>()
        .set_seekable(true);
    for artwork in [true, false] {
        app.global::<riina_ui::PlayerMusicModeState>()
            .set_music_mode_show_album_art(artwork);
        app.window()
            .set_size(LogicalSize::new(300.0, if artwork { 390.0 } else { 72.0 }));
        flush();
        for label in ["Close player", "Return to player"] {
            let action = button(&app, label);
            let position = action.absolute_position();
            let size = action.size();
            assert!(position.y < 45.0 && size.width <= 13.0);
            for other in ["Volume", "Previous media", "Playback position"] {
                let item = field(&app, other);
                let p = item.absolute_position();
                let s = item.size();
                assert!(
                    position.x + size.width <= p.x
                        || p.x + s.width <= position.x
                        || position.y + size.height <= p.y
                        || p.y + s.height <= position.y,
                    "{label} overlaps {other}, artwork={artwork}"
                );
            }
        }
    }
}

#[test]
fn first_pointer_press_opens_subtitle_color_and_changes_an_equalizer_band() {
    let app = player(1);
    app.global::<riina_ui::PlaybackAudioState>()
        .set_audio_equalizer_values(slint::ModelRc::new(slint::VecModel::from(vec![0.0; 10])));
    let changes = Rc::new(RefCell::new(Vec::new()));
    let recorded = changes.clone();
    app.global::<riina_ui::PlayerSidebarActions>()
        .on_set_audio_equalizer(move |index, value| recorded.borrow_mut().push((index, value)));
    focus(&app, &field(&app, "32 Hz equalizer gain"));
    assert!(!changes.borrow().is_empty());
    assert!(
        changes
            .borrow()
            .iter()
            .all(|(index, gain)| *index == 0 && gain.abs() < 0.5)
    );
    switch(&app, 2);
    app.global::<riina_ui::PlaybackSubtitleState>()
        .set_subtitle_text_color_known(true);
    app.global::<riina_ui::PlaybackSubtitleState>()
        .set_subtitle_text_style_available(true);
    flush();
    focus(&app, &field(&app, "Subtitle text color"));
    assert!(
        ElementHandle::find_by_accessible_label(&app, "Subtitle text color red")
            .next()
            .is_some()
    );
}

#[test]
fn auxiliary_acrylic_fills_are_neutral_white_in_both_themes() {
    let _player = player(0);
    let history = PlaybackHistoryWindow::new().unwrap();
    assert_eq!(
        history
            .global::<AuxiliaryPalette>()
            .get_light_acrylic_fill(),
        slint::Color::from_argb_u8(64, 255, 255, 255)
    );
    assert_eq!(
        history.global::<AuxiliaryPalette>().get_dark_acrylic_fill(),
        slint::Color::from_argb_u8(9, 255, 255, 255)
    );
}
