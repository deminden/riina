use super::*;
use crate::{media_open, player_ui::glue_tests::Harness, ui_dialogs};
use riina_core::{FrameSlot, Playback, playlist::PlaylistSort};
use riina_test_support::TempDir;
use riina_ui::CatalogSelection;
use std::time::{Duration, Instant};

#[test]
fn playlist_sources_keep_folder_order_and_share_insertion_rules() {
    let directory = TempDir::new("playlist-folder").unwrap();
    for name in ["clip10.avi", "clip2.avi", "clip2.srt", "all.m3u8"] {
        std::fs::write(directory.path().join(name), []).unwrap();
    }
    let paths = vec![directory.path().to_str().unwrap().to_owned()];
    let expected = ["clip2.avi", "clip10.avi"]
        .map(|name| directory.path().join(name).to_str().unwrap().to_owned())
        .to_vec();
    assert_eq!(
        prepare_command(paths.clone(), Insertion::Append, || false).map_err(String::from),
        Ok(Edit::Add(Command::AppendFiles(expected.clone()).into()))
    );
    assert_eq!(
        prepare_command(paths.clone(), Insertion::Before(Some(42)), || false).map_err(String::from),
        Ok(Edit::Add(
            Command::InsertPlaylistFilesBefore {
                paths: expected,
                before_id: Some(42),
            }
            .into()
        ))
    );
    assert!(prepare_command(paths, Insertion::Append, || true).is_err());

    let shortcut = directory.path().join("stream.url");
    std::fs::write(
        &shortcut,
        "[InternetShortcut]\r\nURL=https://example.test/片 one.mkv?token=%2f+Z\r\n",
    )
    .unwrap();
    assert_eq!(
        prepare_command(
            vec![shortcut.into_os_string().into_string().unwrap()],
            Insertion::Before(Some(42)),
            || false
        )
        .map_err(String::from),
        Ok(Edit::Add(
            Command::InsertPlaylistFilesBefore {
                paths: vec!["https://example.test/%E7%89%87%20one.mkv?token=%2f+Z".into()],
                before_id: Some(42),
            }
            .into()
        ))
    );
}

pub(in crate::player) fn exercise_playlist_edit_order(
    profile: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let player = Harness::start(profile.join("playlist-edit-order/preferences.json"), false)?;
    let app = &player.app;
    let commands = &player.sender;
    let edits = queue(app).unwrap();
    let dialog = app.dialog_state();
    let sidebar = app.sidebar_actions();
    let menu = app.menu_actions();
    let url = "https://example.test/clip.mkv";
    let sort = Command::SortPlaylist(PlaylistSort::FilenameAscending);

    // An earlier folder is still preparing when a URL is submitted and
    // the drop below it has already been resolved.
    hold_for_open(app);
    let first = edits.borrow_mut().reserve(None)?;
    assert!(dialog.invoke_append_playlist_url(url.into()));
    let third = edits.borrow_mut().reserve(None)?;
    let inserted = Command::InsertPlaylistFilesBefore {
        paths: vec!["dropped.avi".into()],
        before_id: Some(42),
    };
    complete(
        app,
        commands,
        &edits,
        third,
        Ok(Edit::Add(inserted.clone().into())),
    );
    menu.invoke_playlist_next();
    let catalog = app.catalog_state();
    catalog.set_playlist(riina_ui::row_model(
        ["42", "43"]
            .map(|token| crate::CatalogRow {
                token: token.into(),
                ..Default::default()
            })
            .to_vec(),
    ));
    menu.invoke_select_item(CatalogSelection::Playlist, "44".into());
    assert_eq!(
        app.get_status(),
        "The playlist item is no longer available."
    );
    menu.invoke_playlist_action(12, "42".into());
    menu.invoke_select_item(CatalogSelection::Playlist, "43".into());
    sidebar.invoke_sort_playlist(0);
    sidebar.invoke_toggle_playlist_shuffle();
    menu.invoke_playlist_action(1, "42".into());
    let folder = Command::AppendFiles(vec!["folder/clip.mkv".into()]);
    complete(
        app,
        commands,
        &edits,
        first,
        Ok(Edit::Add(folder.clone().into())),
    );
    assert!(player.engine.commands.try_recv().is_err());

    let opened = Command::OpenFiles(vec!["opening.mkv".into()]);
    commands.send(opened.clone())?;
    release_after_open(app, commands);
    assert_eq!(
        player.engine.commands.try_iter().collect::<Vec<_>>(),
        [
            opened,
            folder,
            Command::AppendFiles(vec![url.into()]),
            inserted,
            Command::PlaylistNext,
            Command::SelectPlaylistId(42),
            Command::SelectPlaylistId(43),
            sort.clone(),
            Command::TogglePlaylistShuffle,
            Command::RemovePlaylistIds(vec![42])
        ]
    );

    let pending = edits.borrow_mut().reserve(None)?;
    sidebar.invoke_sort_playlist(0);
    assert!(player.engine.commands.try_recv().is_err());
    complete(app, commands, &edits, pending, Err("scan failed".into()));
    assert_eq!(player.engine.commands.try_recv()?, sort);

    let pending = edits.borrow_mut().reserve(None)?;
    let retired = edits.borrow().retired.clone();
    assert!(dialog.invoke_append_playlist_url(url.into()));
    menu.invoke_playlist_action(1, "42".into());
    menu.invoke_playlist_action(4, "".into());
    assert_eq!(
        player.engine.commands.try_iter().collect::<Vec<_>>(),
        [Command::RemovePlaylistIds(vec![42]), Command::ClearPlaylist]
    );
    assert!(retired.load(Ordering::Relaxed));
    assert!(
        !edits
            .borrow_mut()
            .complete(pending, Err("late scan".into()))
    );

    // Both native playlist picker responses go through the real dispatcher.
    let media_generation = app.get_media_request_generation();
    for purpose in [
        ui_dialogs::Purpose::Playlist,
        ui_dialogs::Purpose::PlaylistFolders,
    ] {
        ui_dialogs::dispatch_selection(app, purpose, vec![url.into()], commands.clone(), None)?;
    }
    assert_eq!(app.get_media_request_generation(), media_generation);
    let retired = edits.borrow().retired.clone();
    media_open::invalidate(app);
    assert!(retired.load(Ordering::Relaxed));
    assert!(edits.borrow().slots.is_empty());
    assert!(dialog.invoke_append_playlist_url(url.into()));
    assert_eq!(
        player.engine.commands.try_recv()?,
        Command::AppendFiles(vec![url.into()])
    );
    assert!(player.engine.commands.try_recv().is_err());
    Ok(())
}

pub(in crate::player) fn exercise_playlist_navigation_capture(
    profile: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let player = Harness::start(profile.join("capture/preferences.json"), true)?;
    let app = &player.app;
    let commands = &player.sender;
    let edits = queue(app).unwrap();
    let menu = app.menu_actions();
    let sidebar = app.sidebar_actions();
    let source = Playback {
        generation: 1,
        phase: riina_core::Phase::Paused,
        paused: true,
        seekable: true,
        video: Some(serde_json::from_value(serde_json::json!({
            "w": 320, "h": 180, "dw": 320, "dh": 180, "rotate": 0
        }))?),
        video_filters: Some(Vec::new()),
        ..Default::default()
    };

    // Audio has no picture to wait for.
    player.publish(Playback {
        video: None,
        ..source.clone()
    })?;
    player.engine.commands.try_iter().for_each(drop);
    menu.invoke_playlist_next();
    player.expect(Command::PlaylistNext);

    player.publish(source.clone())?;
    player.engine.commands.try_iter().for_each(drop);
    let folder = Command::AppendFiles(vec!["folder/clip.mkv".into()]);
    let pending = edits.borrow_mut().reserve(None)?;
    app.catalog_state()
        .set_playlist(riina_ui::row_model(vec![crate::CatalogRow {
            token: "42".into(),
            ..Default::default()
        }]));
    menu.invoke_select_item(CatalogSelection::Playlist, "42".into());
    menu.invoke_playlist_previous();
    sidebar.invoke_sort_playlist(0);
    assert!(player.engine.commands.try_recv().is_err());
    complete(
        app,
        commands,
        &edits,
        pending,
        Ok(Edit::Add(folder.clone().into())),
    );
    assert_eq!(
        player.engine.commands.try_iter().collect::<Vec<_>>(),
        [folder, Command::CaptureTransitionFrame]
    );

    let outgoing_frame = || Playback {
        generation: 1,
        transition_frame: FrameSlot {
            generation: Some(1),
            captured_at: Some(Instant::now()),
            ..Default::default()
        },
        ..source.clone()
    };
    player.publish(outgoing_frame())?;
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(80));
    assert_eq!(
        player.engine.commands.try_iter().collect::<Vec<_>>(),
        [
            Command::SelectPlaylistId(42),
            Command::PlaylistPrevious,
            Command::SortPlaylist(PlaylistSort::FilenameAscending),
        ]
    );

    menu.invoke_playlist_next();
    player.expect(Command::CaptureTransitionFrame);
    assert!(
        app.dialog_state()
            .invoke_append_playlist_url("https://example.test/retired.mkv".into())
    );
    menu.invoke_playlist_action(4, "".into());
    assert!(player.engine.commands.try_recv().is_err());
    player.publish(outgoing_frame())?;
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(80));
    assert_eq!(
        player.engine.commands.try_iter().collect::<Vec<_>>(),
        [Command::PlaylistNext, Command::ClearPlaylist]
    );

    // Starting the editor while the navigation waits for its frame keeps the
    // edit on the current file. Additional relative requests stay with it.
    app.window().set_size(slint::LogicalSize::new(800.0, 520.0));
    player.publish(source.clone())?;
    player.engine.commands.try_iter().for_each(drop);
    menu.invoke_playlist_next();
    player.expect(Command::CaptureTransitionFrame);
    let crop = app.crop_state();
    app.invoke_begin_custom_crop();
    assert!(crop.get_crop_editing());
    assert!(matches!(
        player.engine.commands.try_recv()?,
        Command::EnterCrop(_)
    ));
    menu.invoke_playlist_previous();
    player.publish(Playback {
        transition_frame: outgoing_frame().transition_frame,
        ..source.clone()
    })?;
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(80));
    assert!(crop.get_crop_editing());
    let from_editor = player.engine.commands.try_iter().collect::<Vec<_>>();
    assert!(
        from_editor
            .iter()
            .all(|command| matches!(command, Command::VideoViewport(_))),
        "{from_editor:?}"
    );
    crop.invoke_finish_custom_crop(false);
    let after_editor: Vec<_> = player.engine.commands.try_iter().collect();
    assert!(
        after_editor
            .iter()
            .any(|command| matches!(command, Command::ExitCrop { .. }))
    );

    menu.invoke_playlist_next();
    player.expect(Command::CaptureTransitionFrame);
    menu.invoke_close_player();
    player.expect(Command::Stop(Some(
        app.get_media_request_generation().cast_unsigned(),
    )));
    player.publish(outgoing_frame())?;
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(80));
    assert!(player.engine.commands.try_recv().is_err());
    Ok(())
}

pub(in crate::player) fn exercise_scoped_playlist_edits(
    profile: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let player = Harness::start(profile.join("scoped-playlist/preferences.json"), false)?;
    let app = &player.app;
    let sender = &player.sender;
    let edits = queue(app).unwrap();
    let pending = edits.borrow_mut().reserve(None)?;
    let generation = 19;
    let insert = Command::InsertPlaylistTrack {
        path: "desktop.avi".into(),
        after_id: Some(42),
        make_current: false,
    };
    let commands = [insert.clone(), Command::SelectPlaylistId(43)];
    for command in &commands {
        submit_for_media(app, sender, generation, command.clone())?;
    }
    assert!(player.engine.commands.try_recv().is_err());
    let edits_in_order = |queue: &Queue| {
        queue
            .slots
            .iter()
            .filter_map(|slot| match &slot.edit {
                Some(Ok(Edit::Add(intent) | Edit::Navigate(intent))) => {
                    Some((intent.generation, intent.command.clone()))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        edits_in_order(&edits.borrow()),
        commands.clone().map(|command| (Some(generation), command))
    );
    let folder = Command::AppendFiles(vec!["folder/clip.mkv".into()]);
    complete(
        app,
        sender,
        &edits,
        pending,
        Ok(Edit::Add(folder.clone().into())),
    );
    assert_eq!(
        player.engine.commands.try_iter().collect::<Vec<_>>(),
        [folder, commands[0].clone(), commands[1].clone(),]
    );

    let pending = edits.borrow_mut().reserve(None)?;
    submit_for_media(app, sender, generation, insert)?;
    let removal = Command::RemovePlaylistId(42);
    submit_for_media(app, sender, generation, removal.clone())?;
    clear(app, sender)?;
    assert_eq!(
        player.engine.commands.try_iter().collect::<Vec<_>>(),
        [removal, Command::ClearPlaylist,]
    );
    assert!(!edits.borrow_mut().complete(pending, Err("retired".into())));

    hold_for_open(app);
    submit_for_media(
        app,
        sender,
        generation,
        Command::StepPlaylistPreservingPause(riina_core::playlist::Direction::Next),
    )?;
    release_after_open(app, sender);
    assert!(player.engine.commands.try_recv().is_err());
    Ok(())
}

#[test]
fn playlist_edit_errors_keep_their_text() {
    let mut queue = Queue::default();
    for _ in 0..32 {
        queue.reserve(None).unwrap();
    }
    assert_eq!(
        queue.reserve(None).unwrap_err().to_string(),
        "Too many playlist edits are pending"
    );
    let empty = prepare_command(Vec::new(), Insertion::Append, || false);
    assert_eq!(
        empty.unwrap_err().to_string(),
        "No playable files were found for the playlist"
    );
}
