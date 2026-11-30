use super::*;
use crate::{media_open, player_ui::glue_tests::Harness, ui_dialogs};
use riina_core::playlist::PlaylistSort;
use riina_test_support::TempDir;
use riina_ui::{PlayerDialogState, PlayerMenuActions, PlayerSidebarActions};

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
        prepare_command(paths.clone(), Insertion::Append, || false),
        Ok(Edit::Add(Command::AppendFiles(expected.clone())))
    );
    assert_eq!(
        prepare_command(paths.clone(), Insertion::Before(Some(42)), || false),
        Ok(Edit::Add(Command::InsertPlaylistFilesBefore {
            paths: expected,
            before_id: Some(42),
        }))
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
        ),
        Ok(Edit::Add(Command::InsertPlaylistFilesBefore {
            paths: vec!["https://example.test/%E7%89%87%20one.mkv?token=%2f+Z".into()],
            before_id: Some(42),
        }))
    );
}

pub(in crate::player) fn exercise_playlist_edit_order(
    profile: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let player = Harness::start(profile.join("playlist-edit-order/preferences.json"), false)?;
    let app = &player.app;
    let commands = &player.sender;
    let edits = queue(app).unwrap();
    let dialog = app.global::<PlayerDialogState>();
    let sidebar = app.global::<PlayerSidebarActions>();
    let menu = app.global::<PlayerMenuActions>();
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
    assert!(
        edits
            .borrow_mut()
            .complete(third, Ok(Edit::Add(inserted.clone())))
            .is_empty()
    );
    sidebar.invoke_sort_playlist(0);
    sidebar.invoke_toggle_playlist_shuffle();
    menu.invoke_playlist_action(1, "42".into());
    let folder = Command::AppendFiles(vec!["folder/clip.mkv".into()]);
    assert!(
        edits
            .borrow_mut()
            .complete(first, Ok(Edit::Add(folder.clone())))
            .is_empty()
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
            sort.clone(),
            Command::TogglePlaylistShuffle,
            Command::RemovePlaylistIds(vec![42])
        ]
    );

    let pending = edits.borrow_mut().reserve(None)?;
    sidebar.invoke_sort_playlist(0);
    assert!(player.engine.commands.try_recv().is_err());
    let ready = edits
        .borrow_mut()
        .complete(pending, Err("scan failed".into()));
    publish(app, commands, ready);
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
        edits
            .borrow_mut()
            .complete(pending, Err("late scan".into()))
            .is_empty()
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
