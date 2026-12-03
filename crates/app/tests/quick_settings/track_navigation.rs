use super::*;
use slint::ComponentHandle;

#[expect(
    clippy::panic,
    reason = "A missing track row must fail the test with its label"
)]
fn track_row(app: &PlayerWindow, label: &str) -> ElementHandle {
    ElementHandle::find_by_accessible_label(app, label)
        .find(|element| {
            element.accessible_role() == Some(i_slint_backend_testing::AccessibleRole::ListItem)
        })
        .unwrap_or_else(|| panic!("Missing track row: {label}"))
}

fn tracks(count: usize, selected: usize) -> slint::ModelRc<CatalogRow> {
    slint::ModelRc::new(slint::VecModel::from(
        (0..count)
            .map(|index| CatalogRow {
                token: if index == 0 {
                    "no".into()
                } else {
                    index.to_string().into()
                },
                label: format!("Track {index}").into(),
                language: if index == 0 {
                    "".into()
                } else {
                    "English".into()
                },
                selected: index == selected,
                ..Default::default()
            })
            .collect::<Vec<_>>(),
    ))
}

fn set_tracks(app: &PlayerWindow, kind: i32, count: usize, selected: usize) {
    set_track_model(app, kind, tracks(count, selected), selected);
}

#[expect(
    clippy::panic,
    reason = "An unknown track kind is a test fixture error"
)]
fn set_track_model(
    app: &PlayerWindow,
    kind: i32,
    model: slint::ModelRc<CatalogRow>,
    selected: usize,
) {
    match kind {
        1 => {
            app.global::<riina_ui::PlaybackAudioState>()
                .set_audio_track_selected_index(selected as i32);
            app.global::<riina_ui::PlaybackAudioState>()
                .set_audio_tracks(model);
        }
        6 => {
            app.global::<riina_ui::PlaybackVideoState>()
                .set_video_track_selected_index(selected as i32);
            app.global::<riina_ui::PlaybackVideoState>()
                .set_video_tracks(model);
        }
        2 => {
            app.global::<riina_ui::PlaybackSubtitleState>()
                .set_subtitle_track_selected_index(selected as i32);
            app.global::<riina_ui::PlaybackSubtitleState>()
                .set_subtitle_tracks(model);
        }
        5 => {
            app.global::<riina_ui::PlaybackSubtitleState>()
                .set_secondary_subtitle_track_selected_index(selected as i32);
            app.global::<riina_ui::PlaybackSubtitleState>()
                .set_secondary_subtitle_tracks(model);
        }
        _ => panic!("Not a Quick Settings track kind"),
    }
    flush();
}

fn row_label(kind: i32, index: usize) -> String {
    let prefix = match kind {
        2 => "Primary subtitle: ",
        5 => "Secondary subtitle: ",
        _ => "",
    };
    format!("{prefix}Track {index}")
}

fn navigation(kind: i32) {
    let selection = match kind {
        1 => CatalogSelection::AudioTrack,
        2 => CatalogSelection::PrimarySubtitle,
        5 => CatalogSelection::SecondarySubtitle,
        _ => CatalogSelection::VideoTrack,
    };
    let app = player(if kind == 5 { 2 } else { kind });
    set_tracks(&app, kind, 8, 2);
    let selected = Rc::new(RefCell::new(Vec::new()));
    let received = selected.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |kind, token| received.borrow_mut().push((kind, token.to_string())));
    let playback = Rc::new(std::cell::Cell::new(0));
    let received = playback.clone();
    app.global::<riina_ui::PlayerControlActions>()
        .on_dispatch_key_binding(move |_, _, _, _, _, _| {
            received.set(received.get() + 1);
            false
        });
    focus(&app, &track_row(&app, &row_label(kind, 2)));
    selected.borrow_mut().clear();
    // No backend echo: fast repeated input must advance its own cursor, rather
    // than repeatedly choosing the neighbor of the last observed selection.
    for pressed in [Key::DownArrow, Key::DownArrow, Key::DownArrow] {
        key(&app, pressed);
    }
    assert_eq!(
        &*selected.borrow(),
        &[
            (selection, "3".into()),
            (selection, "4".into()),
            (selection, "5".into())
        ]
    );
    let top = track_row(&app, &row_label(kind, 5)).absolute_position().y;
    let list = field(
        &app,
        match kind {
            1 => "Audio tracks",
            6 => "Video tracks",
            2 => "Primary subtitle tracks",
            _ => "Secondary subtitle tracks",
        },
    );
    assert!(top >= list.absolute_position().y);
    assert!(top + 26.0 <= list.absolute_position().y + list.size().height);
    assert_eq!(
        track_row(&app, &row_label(kind, 2)).accessible_item_selected(),
        Some(true),
        "Focus is not an engine observation"
    );
    assert_eq!(
        track_row(&app, &row_label(kind, 5)).accessible_item_selected(),
        Some(false)
    );
    // A model replacement must preserve the keyboard owner and pending cursor.
    set_tracks(&app, kind, 8, 4);
    selected.borrow_mut().clear();
    for pressed in [
        Key::UpArrow,
        Key::End,
        Key::DownArrow,
        Key::Home,
        Key::UpArrow,
        Key::Return,
    ] {
        key(&app, pressed);
    }
    key(&app, " ");
    assert_eq!(
        &*selected.borrow(),
        &[
            (selection, "4".into()),
            (selection, "7".into()),
            (selection, "7".into()),
            (selection, "no".into()),
            (selection, "no".into()),
            (selection, "no".into()),
            (selection, "no".into())
        ]
    );
    assert_eq!(playback.get(), 0);

    // Model updates can insert or reorder a stream while the keyboard owns it.
    key(&app, Key::DownArrow);
    key(&app, Key::DownArrow);
    let source = tracks(8, 4);
    let reordered = slint::ModelRc::new(slint::VecModel::from(
        [0, 6, 4, 2, 3, 1, 5, 7]
            .into_iter()
            .filter_map(|index| slint::Model::row_data(&source, index))
            .collect::<Vec<_>>(),
    ));
    set_track_model(&app, kind, reordered, 2);
    selected.borrow_mut().clear();
    key(&app, Key::Return);
    key(&app, Key::DownArrow);
    assert_eq!(
        &*selected.borrow(),
        &[(selection, "2".into()), (selection, "3".into())]
    );

    let remaining = slint::ModelRc::new(slint::VecModel::from(
        [0, 6, 4, 2, 1, 5, 7]
            .into_iter()
            .filter_map(|index| slint::Model::row_data(&source, index))
            .collect::<Vec<_>>(),
    ));
    set_track_model(&app, kind, remaining, 2);
    selected.borrow_mut().clear();
    key(&app, Key::Return);
    assert_eq!(&*selected.borrow(), &[(selection, "1".into())]);
}

#[test]
fn audio_arrows_advance_and_reveal_without_waiting_for_observations() {
    navigation(1);
}
#[test]
fn video_arrows_advance_and_reveal_without_waiting_for_observations() {
    navigation(6);
}
#[test]
fn primary_subtitle_arrows_keep_their_lane_and_keyboard_owner() {
    navigation(2);
}
#[test]
fn secondary_subtitle_arrows_keep_their_lane_and_keyboard_owner() {
    navigation(5);
}

#[test]
fn track_prefix_and_composition_keep_the_focused_lane_on_both_sidebar_edges() {
    let app = player(1);
    let sidebar = app.global::<PlayerSidebarState>();
    let input = app.global::<CatalogTypeSelect>();
    let selected = Rc::new(RefCell::new(Vec::new()));
    let observed = selected.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |lane, token| observed.borrow_mut().push((lane, token.to_string())));
    let shortcuts = Rc::new(std::cell::Cell::new(0));
    let observed = shortcuts.clone();
    app.global::<PlayerControlActions>()
        .on_dispatch_key_binding(move |key, control, _, _, meta, _| {
            let matched = key == "2" && (control || meta);
            if matched {
                observed.set(observed.get() + 1);
            }
            matched
        });
    input.on_find_track_prefix(|_, text| if text == "T" { 4 } else { -1 });

    for leading in [false, true] {
        sidebar.set_sidebar(0);
        sidebar.set_leading_sidebar(0);
        sidebar.set_settings_at_leading(leading);
        if leading {
            sidebar.set_leading_sidebar(1);
        } else {
            sidebar.set_sidebar(1);
        }
        set_tracks(&app, 1, 8, 1);
        focus(&app, &track_row(&app, "Track 1"));
        assert_eq!(input.get_target().owner, CatalogInputOwner::Track);
        assert_eq!(input.get_track_kind(), CatalogSelection::AudioTrack);
        selected.borrow_mut().clear();
        key(&app, "T");
        assert_eq!(input.get_track_cursor(), 4);
        assert_eq!(
            &*selected.borrow(),
            &[(CatalogSelection::AudioTrack, "4".into())]
        );

        input.set_committed_track_token("6".into());
        flush();
        assert_eq!(input.get_track_cursor(), 6);
        assert_eq!(
            selected.borrow().last(),
            Some(&(CatalogSelection::AudioTrack, "6".into()))
        );
        assert_eq!(
            app.global::<PlaybackAudioState>()
                .get_audio_track_selected_index(),
            1,
            "Opening a matching row leaves the observed selection with the engine"
        );

        app.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Control.into(),
        });
        key(&app, "2");
        app.window().dispatch_event(WindowEvent::KeyReleased {
            text: Key::Control.into(),
        });
        assert_eq!(shortcuts.get(), 1 + u32::from(leading));
        assert_eq!(input.get_track_cursor(), 6);

        focus(&app, &field(&app, "Audio delay in seconds"));
        assert_eq!(input.get_target().owner, CatalogInputOwner::None);
        let count = selected.borrow().len();
        input.set_committed_track_token("7".into());
        flush();
        assert_eq!(selected.borrow().len(), count);
    }
}

#[test]
fn tab_visits_the_list_once_and_focus_alone_does_not_switch_tracks() {
    let app = player(1);
    connect_settings_tabs(&app);
    set_tracks(&app, 1, 8, 2);
    let selected = Rc::new(RefCell::new(Vec::new()));
    let received = selected.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |_, token| received.borrow_mut().push(token.to_string()));
    let browsed = Rc::new(std::cell::Cell::new(0));
    let received = browsed.clone();
    app.global::<PlayerMenuActions>()
        .on_browse_files(move |_| received.set(received.get() + 1));
    focus(&app, &tab(&app, "Audio"));
    key(&app, Key::Tab);
    assert!(selected.borrow().is_empty());
    key(&app, Key::DownArrow);
    assert_eq!(&*selected.borrow(), &["3"]);
    key(&app, Key::Tab);
    key(&app, Key::Return);
    assert_eq!(browsed.get(), 1, "Rows must not add separate Tab stops");
}

#[test]
fn disabled_and_empty_lists_cannot_dispatch_stale_track_tokens() {
    let app = player(1);
    set_tracks(&app, 1, 8, 2);
    let selected = Rc::new(RefCell::new(Vec::new()));
    let received = selected.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |_, token| received.borrow_mut().push(token.to_string()));
    let row = track_row(&app, "Track 2");
    focus(&app, &row);
    selected.borrow_mut().clear();
    app.set_loaded(false);
    flush();
    row.invoke_accessible_default_action();
    key(&app, Key::Return);
    assert!(selected.borrow().is_empty());
    app.set_loaded(true);
    set_tracks(&app, 1, 0, 0);
    key(&app, Key::DownArrow);
    key(&app, Key::Return);
    assert!(selected.borrow().is_empty());
}

#[test]
fn language_badges_fit_the_name_and_narrow_card_in_both_themes() {
    let app = player(6);
    app.global::<riina_ui::PlaybackVideoState>()
        .set_video_tracks(slint::ModelRc::new(slint::VecModel::from(vec![
            CatalogRow {
                token: "1".into(),
                label: "Video with a long track title".into(),
                language: "Português (Brasil)".into(),
                selected: true,
                ..Default::default()
            },
        ])));
    for dark in [false, true] {
        app.global::<riina_ui::PlayerAppearance>()
            .set_dark_theme(dark);
        for width in [285.0, 440.0, 960.0] {
            app.window().set_size(LogicalSize::new(width, 900.0));
            flush();
            let row = track_row(&app, "Video with a long track title");
            let name = descendant(&row, "QuickSettingsTrackList::name-caption");
            let badge = descendant(&row, "QuickSettingsTrackList::language-tag");
            assert!(
                badge.size().width > 38.0,
                "The language badge must grow beyond its old fixed frame"
            );
            assert!(badge.size().width <= row.size().width * 0.45 + 0.5);
            assert!(name.size().width > 0.0);
            assert!(
                name.absolute_position().x + name.size().width + 4.0 <= badge.absolute_position().x
            );
            assert!(
                badge.absolute_position().x + badge.size().width
                    <= row.absolute_position().x + row.size().width
            );
        }
    }
}

#[test]
fn page_navigation_and_a_shorter_model_keep_the_cursor_in_bounds() {
    let app = player(1);
    set_tracks(&app, 1, 12, 1);
    let selected = Rc::new(RefCell::new(Vec::new()));
    let received = selected.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |_, token| received.borrow_mut().push(token.to_string()));
    focus(&app, &track_row(&app, "Track 1"));
    selected.borrow_mut().clear();
    key(&app, Key::PageDown);
    key(&app, Key::PageDown);
    key(&app, Key::PageUp);
    assert_eq!(&*selected.borrow(), &["4", "7", "4"]);
    set_tracks(&app, 1, 2, 0);
    selected.borrow_mut().clear();
    key(&app, Key::Return);
    assert_eq!(
        &*selected.borrow(),
        &["1"],
        "A shortened list must not retain an obsolete token"
    );
}

#[test]
fn keyboard_reveals_track_rows_inside_a_sidebar_shorter_than_the_card() -> Result<(), &'static str>
{
    short_sidebar_track_navigation(false, false)
}

#[test]
fn keyboard_reveals_track_rows_below_the_in_window_menu() -> Result<(), &'static str> {
    short_sidebar_track_navigation(true, true)
}

fn short_sidebar_track_navigation(in_window_menu: bool, leading: bool) -> Result<(), &'static str> {
    let app = player(0);
    let sidebar = app.global::<riina_ui::PlayerSidebarState>();
    sidebar.set_settings_at_leading(leading);
    if in_window_menu {
        app.set_player_menu_labels(slint::ModelRc::new(slint::VecModel::from(vec![
            "File".into(),
            "Playback".into(),
        ])));
    }
    let requests = Rc::new(RefCell::new(Vec::new()));
    let received = requests.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |_, token| received.borrow_mut().push(token.to_string()));
    for (pane, kind) in [(1, 1), (6, 6), (2, 2), (2, 5)] {
        app.window().set_size(LogicalSize::new(285.0, 720.0));
        if leading {
            sidebar.set_leading_sidebar(pane);
        } else {
            sidebar.set_sidebar(pane);
        }
        set_tracks(&app, kind, 8, 0);
        let viewport = ElementHandle::find_by_element_id(&app, "PlayerWindow::scroll-page")
            .next()
            .ok_or("Missing Quick Settings scroll page")?;
        i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
        flush();
        // Establish keyboard focus before shrinking, including for the secondary
        // list, whose first row starts outside the short viewport.
        track_row(&app, &row_label(kind, 0)).invoke_accessible_default_action();
        key(&app, Key::End);
        requests.borrow_mut().clear();
        let client_height = 120.0;
        app.window()
            .set_size(LogicalSize::new(285.0, client_height));
        flush();
        let top = viewport.absolute_position().y;
        let height = viewport.size().height;
        assert!(
            (26.0..98.0).contains(&height),
            "Viewport height with in-window menu={in_window_menu}: {height}"
        );
        assert!(
            top >= 0.0 && top + height <= client_height,
            "Viewport ends at {} in a {client_height}-point client with in-window menu={in_window_menu}",
            top + height,
        );

        let visible = |index| {
            let row = track_row(&app, &row_label(kind, index));
            let y = row.absolute_position().y;
            assert!(
                y >= top && y + row.size().height <= top + height,
                "Track {index} in list {kind} with in-window menu={in_window_menu} starts at {y}, viewport spans {top} to {}",
                top + height,
            );
        };
        visible(7);
        let source = tracks(8, 0);
        let reordered = slint::ModelRc::new(slint::VecModel::from(
            [0, 7, 1, 2, 3, 4, 5, 6]
                .into_iter()
                .filter_map(|index| slint::Model::row_data(&source, index))
                .collect::<Vec<_>>(),
        ));
        set_track_model(&app, kind, reordered, 0);
        visible(7);
        assert!(
            requests.borrow().is_empty(),
            "Reflow must not switch tracks"
        );
        key(&app, Key::Return);
        assert_eq!(&*requests.borrow(), &["7"]);
        key(&app, Key::Home);
        visible(0);
    }
    Ok(())
}
