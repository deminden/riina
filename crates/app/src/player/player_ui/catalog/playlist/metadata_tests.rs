use super::*;

#[test]
fn playlist_marks_the_playing_row_while_the_queue_cursor_advances()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let catalog = app.global::<riina_ui::PlayerCatalogState>();
    let entries = [1, 2]
        .map(|id| riina_core::PlaylistEntry {
            id,
            filename: "https://media.example/duplicate.mkv".into(),
            title: None,
            current: id == 1,
            playing: id == 1,
        })
        .to_vec();
    let mut state = Playback {
        phase: Phase::Paused,
        playlist: entries.clone().into(),
        ..Playback::default()
    };
    let metadata = MetadataSnapshot::default();
    let flags = || {
        catalog
            .get_playlist()
            .iter()
            .map(|row| (row.current, row.playing))
            .collect::<Vec<_>>()
    };
    update(&app, &state, &metadata);
    assert_eq!(flags(), [(true, true), (false, false)]);

    let mut entries = entries;
    entries[0].current = false;
    entries[1].current = true;
    state.phase = Phase::Loading;
    state.playlist = entries.clone().into();
    update(&app, &state, &metadata);
    assert_eq!(flags(), [(false, true), (true, false)]);

    entries[0].playing = false;
    state.playlist = entries.clone().into();
    update(&app, &state, &metadata);
    assert_eq!(flags(), [(false, false), (true, false)]);

    entries[1].playing = true;
    state.phase = Phase::Paused;
    state.playlist = entries.into();
    update(&app, &state, &metadata);
    assert_eq!(flags(), [(false, false), (true, true)]);
    Ok(())
}

#[test]
fn playlist_keyboard_activation_follows_the_focused_entry_after_a_reorder()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    for music_mode in [false, true] {
        exercise_reorder_focus(music_mode)?;
    }
    Ok(())
}

fn exercise_reorder_focus(music_mode: bool) -> Result<(), slint::PlatformError> {
    use i_slint_backend_testing::ElementHandle;
    use riina_ui::{CatalogSelection, PlayerMusicModeState};
    use slint::platform::{Key, WindowEvent};
    use std::cell::RefCell;

    let app = PlayerWindow::new()?;
    riina_ui::bind_playlist_viewports(&app);
    app.set_loaded(true);
    app.global::<riina_ui::PlayerPreferences>()
        .set_disable_animations(true);
    let sidebar = app.global::<PlayerSidebarState>();
    sidebar.set_playlist_at_leading(false);
    sidebar.set_sidebar(4);
    let music = app.global::<PlayerMusicModeState>();
    music.set_music_mode(music_mode);
    music.set_music_mode_show_playlist(music_mode);
    music.set_music_mode_show_album_art(false);
    app.window().set_size(slint::PhysicalSize::new(760, 510));
    app.show()?;
    let mut state = Playback {
        phase: Phase::Paused,
        playlist: [(1, "One".to_owned()), (2, "Two".to_owned())]
            .into_iter()
            .chain((3..=2048).map(|id| (id, format!("Clip {id}"))))
            .map(|(id, title)| riina_core::PlaylistEntry {
                id,
                filename: format!("{title}.mkv"),
                title: Some(title),
                current: id == 1,
                playing: id == 1,
            })
            .collect::<Vec<_>>()
            .into(),
        ..Playback::default()
    };
    let selected = Rc::new(RefCell::new(None));
    let observed = selected.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |kind, token| {
            *observed.borrow_mut() = Some((kind, token));
        });
    let flush = slint::platform::update_timers_and_animations;
    let press = |text: SharedString| {
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
        flush();
    };
    update(&app, &state, &MetadataSnapshot::default());
    flush();
    i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
    flush();
    let catalog = app.global::<riina_ui::PlayerCatalogState>();
    let slots = || {
        if music_mode {
            catalog.get_music_playlist_slots()
        } else {
            catalog.get_trailing_playlist_slots()
        }
    };
    assert!(slots().row_count() < 40);
    assert!(!slots().iter().any(|row| row.token == "2048"));
    let label = if music_mode { "Two" } else { "Two, Two.mkv" };
    ElementHandle::find_by_accessible_label(&app, label)
        .next()
        .unwrap()
        .invoke_accessible_default_action();
    flush();
    let interaction = app.global::<PlaylistInteraction>();
    assert_eq!(interaction.get_focused_playlist_token(), "2");
    press(Key::Return.into());
    assert_eq!(
        selected.take(),
        Some((CatalogSelection::Playlist, "2".into()))
    );

    press(Key::End.into());
    assert_eq!(interaction.get_focused_playlist_token(), "2048");
    assert!(slots().row_count() < 40);
    let viewport = if music_mode {
        sidebar.get_music_list_drop_viewport()
    } else {
        sidebar.get_trailing_list_drop_viewport()
    };
    assert!(viewport.content_y < -50_000.0);
    press(Key::Home.into());
    assert_eq!(interaction.get_focused_playlist_token(), "1");
    press(Key::DownArrow.into());
    assert_eq!(interaction.get_focused_playlist_token(), "2");

    exercise_bulk_insert(&app, &mut state, label);
    assert!(slots().row_count() < 40);
    press(Key::Return.into());
    assert_eq!(
        selected.take(),
        Some((CatalogSelection::Playlist, "2".into()))
    );

    let mut rows = state.playlist.to_vec();
    rows.rotate_left(2);
    state.playlist = rows.into();
    update(&app, &state, &MetadataSnapshot::default());
    flush();
    press(Key::Return.into());
    assert_eq!(
        selected.take(),
        Some((CatalogSelection::Playlist, "2".into()))
    );
    assert!(slots().row_count() < 40);
    Ok(())
}

fn exercise_bulk_insert(app: &PlayerWindow, state: &mut Playback, label: &str) {
    use i_slint_backend_testing::ElementHandle;
    use riina_ui::PlayerSidebarActions;
    use slint::{
        LogicalPosition,
        platform::{PointerEventButton, WindowEvent},
    };
    use std::cell::RefCell;

    let catalog = app.global::<riina_ui::PlayerCatalogState>();
    let current = catalog.get_playlist();
    let source = current.clone();
    let actions = app.global::<PlayerSidebarActions>();
    actions.on_select_playlist_row(move |index, _, _| {
        let row = source.row_data(usize::try_from(index).unwrap()).unwrap();
        ModelRc::new(VecModel::from(vec![row.token]))
    });
    let drop_tokens = Rc::new(RefCell::new(None));
    let observed = drop_tokens.clone();
    actions.on_reorder_playlist(move |tokens, _| {
        observed.replace(Some(tokens.iter().collect::<Vec<_>>()));
    });
    let row = ElementHandle::find_by_accessible_label(app, label)
        .next()
        .unwrap();
    let origin = row.absolute_position();
    let start = LogicalPosition::new(origin.x + 32.0, origin.y + 10.0);
    let end = LogicalPosition::new(start.x, start.y + 16.0);
    let pointer = |event| app.window().dispatch_event(event);
    let flush = slint::platform::update_timers_and_animations;
    pointer(WindowEvent::PointerPressed {
        position: start,
        button: PointerEventButton::Left,
    });
    pointer(WindowEvent::PointerMoved { position: end });
    flush();
    let interaction = app.global::<PlaylistInteraction>();
    assert!(interaction.get_playlist_drag_active());
    assert_eq!(interaction.get_playlist_drag_token(), "2");

    let mut rows = state.playlist.to_vec();
    rows.splice(
        1..1,
        (2049..=6144).map(|id| riina_core::PlaylistEntry {
            id,
            filename: format!("Inserted {id}.mkv"),
            title: None,
            current: false,
            playing: false,
        }),
    );
    state.playlist = rows.into();
    update(app, state, &MetadataSnapshot::default());
    flush();
    assert!(catalog.get_playlist() == current);
    assert_eq!(current.row_count(), 6144);
    assert_eq!(current.row_data(4097).unwrap().token, "2");
    assert!(interaction.get_playlist_drag_active());
    assert_eq!(interaction.get_focused_playlist_token(), "2");

    pointer(WindowEvent::PointerReleased {
        position: end,
        button: PointerEventButton::Left,
    });
    flush();
    assert_eq!(drop_tokens.take(), Some(vec![SharedString::from("2")]));
    assert!(!interaction.get_playlist_drag_active());

    interaction.set_playlist_drag_token("3".into());
    interaction.set_playlist_drag_active(true);
    let mut rows = state.playlist.to_vec();
    rows.retain(|entry| entry.id != 3);
    state.playlist = rows.into();
    update(app, state, &MetadataSnapshot::default());
    assert!(!interaction.get_playlist_drag_active());
    assert!(interaction.get_playlist_drag_token().is_empty());
}

#[test]
fn playlist_duration_summary_requires_every_item_and_tracks_the_selection()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    slint::select_bundled_translation("en")?;
    let catalog = app.global::<riina_ui::PlayerCatalogState>();
    let row = |seconds: f32, selected| CatalogRow {
        duration_label: duration_label(f64::from(seconds)).into(),
        duration_seconds: seconds,
        selected,
        ..CatalogRow::default()
    };
    let publish = |first, second| {
        catalog.set_playlist(ModelRc::new(VecModel::from(vec![first, second])));
        refresh_duration_summary(&app);
    };
    publish(row(5.5, true), row(3.0, false));
    for (locale, selected, total) in [
        ("en", "0:05 of 0:08 selected", "0:08 in total"),
        ("ru", "Выбрано 0:05 из 0:08", "Всего 0:08"),
        (
            "ar",
            "تم تحديد \u{2066}0:05\u{2069} من \u{2066}0:08\u{2069}",
            "الإجمالي \u{2066}0:08\u{2069}",
        ),
    ] {
        slint::select_bundled_translation(locale)?;
        publish(row(5.5, true), row(3.0, false));
        assert_eq!(catalog.get_playlist_duration_summary(), selected);
        publish(row(5.5, false), row(3.0, false));
        assert_eq!(catalog.get_playlist_duration_summary(), total);
    }
    publish(row(5.5, false), CatalogRow::default());
    assert!(catalog.get_playlist_duration_summary().is_empty());
    slint::select_bundled_translation("en")?;
    Ok(())
}

#[test]
fn a_played_stream_keeps_its_duration_after_advancing_to_another_row()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let entries = [
        "https://media.example/clip.mkv?part=one",
        "https://media.example/clip.mkv?part=two",
    ]
    .into_iter()
    .enumerate()
    .map(|(index, filename)| riina_core::PlaylistEntry {
        id: i64::try_from(index).unwrap(),
        filename: filename.into(),
        title: None,
        current: index == 0,
        playing: index == 0,
    })
    .collect::<Vec<_>>();
    let mut state = Playback {
        phase: Phase::Playing,
        duration: Some(13.0),
        playlist: entries.into(),
        ..Playback::default()
    };
    let catalog = app.global::<riina_ui::PlayerCatalogState>();
    update(&app, &state, &MetadataSnapshot::default());
    assert_eq!(
        catalog.get_playlist().row_data(0).unwrap().duration_label,
        "0:13"
    );
    assert!(catalog.get_playlist_duration_summary().is_empty());

    let mut rows = state.playlist.to_vec();
    for row in &mut rows {
        row.current = !row.current;
        row.playing = !row.playing;
    }
    state.playlist = rows.into();
    state.duration = Some(9.0);
    update(&app, &state, &MetadataSnapshot::default());
    assert_eq!(
        catalog.get_playlist().row_data(0).unwrap().duration_label,
        "0:13"
    );
    assert_eq!(catalog.get_playlist_duration_summary(), "0:22 in total");
    Ok(())
}

#[test]
fn saved_progress_stays_with_the_media_across_row_moves_and_duration_changes()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let directory = riina_test_support::TempDir::new("playlist-resume-rows").unwrap();
    let path = directory.path().join("resume.mkv");
    let filename = path.to_string_lossy().into_owned();
    let watched = riina_core::PlaylistEntry {
        id: 1,
        filename: filename.clone(),
        title: None,
        current: true,
        playing: true,
    };
    let unreadable = riina_core::PlaylistEntry {
        id: 2,
        filename: directory
            .path()
            .join("unknown.mkv")
            .to_string_lossy()
            .into_owned(),
        title: None,
        current: false,
        playing: false,
    };
    let positions = resume::Positions::from([(filename, 5.0), (unreadable.filename.clone(), 5.0)]);
    let mut state = Playback {
        phase: Phase::Paused,
        position: Some(2.0),
        duration: Some(10.0),
        playlist: vec![watched.clone(), unreadable.clone()].into(),
        ..Playback::default()
    };
    let rows = || {
        app.global::<riina_ui::PlayerCatalogState>()
            .get_playlist()
            .iter()
            .map(|row| (row.token.to_string(), row.resume_fraction))
            .collect::<Vec<_>>()
    };

    let metadata = MetadataSnapshot {
        positions: Some(Arc::new(positions)),
        ..MetadataSnapshot::default()
    };
    update(&app, &state, &metadata);
    assert_eq!(rows(), [("1".into(), 0.5), ("2".into(), 0.0)]);
    state.playlist = vec![unreadable, watched].into();
    state.duration = Some(3.0);
    update(&app, &state, &metadata);
    assert_eq!(rows(), [("2".into(), 0.0), ("1".into(), 1.0)]);
    update(&app, &state, &MetadataSnapshot::default());
    assert_eq!(rows(), [("2".into(), 0.0), ("1".into(), 0.0)]);
    Ok(())
}

#[test]
fn expanding_an_episode_preserves_its_full_title_and_survives_reordering()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let paths = [
        "Show name - 1.avi",
        "Show name - 2.avi",
        "Show name - 3.avi",
    ]
    .map(str::to_owned);
    let entries = paths
        .iter()
        .enumerate()
        .map(|(index, filename)| riina_core::PlaylistEntry {
            id: i64::try_from(index).unwrap(),
            filename: filename.clone(),
            title: None,
            current: false,
            playing: false,
        })
        .collect::<Vec<_>>();
    let mut state = Playback {
        playlist: entries.into(),
        ..Playback::default()
    };
    let metadata = MetadataSnapshot {
        series: Some(Arc::new(series::Series::from_files(&paths))),
        ..MetadataSnapshot::default()
    };
    let row = |index| {
        app.global::<riina_ui::PlayerCatalogState>()
            .get_playlist()
            .row_data(index)
            .unwrap()
    };
    update(&app, &state, &metadata);
    assert_eq!(row(0).series_prefix.as_str(), "Show name - ");
    assert_eq!(row(0).label.as_str(), paths[0]);
    assert_eq!(row(0).episode_label.as_str(), "1.avi");
    assert!(!row(0).series_expanded);
    toggle_series_prefix(&app, "0");
    assert!(row(0).series_expanded);
    assert!(!row(1).series_expanded);
    let mut rows = state.playlist.to_vec();
    rows.swap(0, 2);
    state.playlist = rows.into();
    update(&app, &state, &metadata);
    assert_eq!(row(2).token.as_str(), "0");
    assert!(row(2).series_expanded);
    let mut rows = state.playlist.to_vec();
    rows[2].title = Some("Custom display title".into());
    state.playlist = rows.into();
    update(&app, &state, &metadata);
    assert_eq!(row(2).label.as_str(), "Custom display title");
    assert!(row(2).series_prefix.is_empty());
    Ok(())
}

#[test]
fn metadata_refresh_coalesces_changes_into_one_tick() -> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let refresh = install_metadata_refresh(
        &app,
        crate::PlaybackStore::default(),
        Path::new("preferences.json"),
        series::Cache::default(),
    );
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(300));
    assert!(!refresh._timer.running());

    let preferences = app.global::<riina_ui::PlayerPreferences>();
    preferences.set_playlist_show_metadata(false);
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    assert!(!refresh._timer.running());

    preferences.set_playlist_show_metadata(true);
    preferences.set_playlist_show_metadata_in_music_mode(false);
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    assert!(app.get_show_playlist_metadata());
    assert!(refresh._timer.running());
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(299));
    app.invoke_refresh_playlist_metadata();
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
    assert!(!refresh._timer.running());
    Ok(())
}
