use super::{ApplicationServices, Harness, InitialMedia, drain_observations};
use crate::{PlayerWindow, WelcomeWindow};
use riina_core::{Command, Playback, Preferences, RecentMedia};
use riina_ui::PlayerMenuActions;
use slint::{ComponentHandle, Model};
use std::{
    path::Path,
    sync::mpsc::TryRecvError,
    time::{Duration, Instant},
};

pub(super) fn exercise_recent_folder(profile: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let profile = profile.join("recent-folder");
    let folder = profile.join("Session #2%20");
    std::fs::create_dir_all(&folder)?;
    let early = folder.join("Clip 2.mkv");
    let late = folder.join("Clip 10.mkv");
    for path in [&late, &early, &folder.join("notes.txt")] {
        std::fs::write(path, [])?;
    }
    let reference = url::Url::from_directory_path(&folder)
        .map_err(|()| "Could not make a local URL for the recent folder")?
        .to_string();
    let path = profile.join("preferences.json");
    let settings = Preferences {
        allow_multiple_windows: false,
        recent_open_documents: vec![RecentMedia {
            path: reference.clone(),
            title: "Session #2%20".into(),
            position: 0.0,
        }],
        ..Preferences::default()
    };
    std::fs::write(&path, serde_json::to_vec(&settings)?)?;
    let player = Harness::start(path, false)?;
    player.app.set_player_manager_ready(true);
    player
        .app
        .global::<PlayerMenuActions>()
        .invoke_open_recent_path(reference.into());

    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        match player.engine.commands.try_recv() {
            Ok(command) => {
                assert_eq!(
                    command,
                    Command::OpenFiles(vec![
                        early.to_string_lossy().into_owned(),
                        late.to_string_lossy().into_owned(),
                    ])
                );
                player.expect_idle();
                return Ok(());
            }
            Err(TryRecvError::Empty) if std::time::Instant::now() < deadline => {
                slint::invoke_from_event_loop(|| {
                    let _ = slint::quit_event_loop();
                })?;
                slint::run_event_loop_until_quit()?;
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(error) => return Err(format!("Recent folder did not open: {error}").into()),
        }
    }
}

pub(super) fn exercise_shared_recents(profile: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let directory = profile.join("shared-recents");
    std::fs::create_dir_all(&directory)?;
    let path = directory.join("preferences.json");
    let old_media = directory.join("first.mkv");
    let new_media = directory.join("second.mkv");
    std::fs::write(&old_media, b"first")?;
    std::fs::write(&new_media, b"second")?;
    let old_media = old_media.to_string_lossy().into_owned();
    let new_media = new_media.to_string_lossy().into_owned();
    let original = riina_core::RecentMedia {
        path: old_media.clone(),
        title: "first.mkv".into(),
        position: 18.0,
    };
    let alias = riina_core::RecentMedia {
        path: url::Url::from_file_path(&old_media)
            .map_err(|()| "Could not make a file URL for the recent item")?
            .into(),
        ..original.clone()
    };
    let prefs = Preferences {
        resume_last_position: true,
        recent_media: vec![original.clone()],
        recent_open_documents: vec![original, alias],
        ..Preferences::default()
    };
    std::fs::write(&path, serde_json::to_vec(&prefs)?)?;
    let application = ApplicationServices::default();
    let welcome = WelcomeWindow::new()?;
    let first = Harness::start_in_application(
        path.clone(),
        false,
        InitialMedia::default(),
        application.clone(),
        Some(&welcome),
    )?;
    let second = Harness::start_in_application(
        path.clone(),
        false,
        InitialMedia::default(),
        application.clone(),
        None,
    )?;
    let menu_rows = |app: &PlayerWindow| {
        app.global::<riina_ui::PlayerCatalogState>()
            .get_recent_open_menu_rows()
    };
    await_welcome_resume(&welcome, &old_media)?;
    assert_eq!(welcome.get_recent_documents().row_count(), 0);
    assert_eq!(menu_rows(&first.app).row_count(), 1);
    crate::ui_dialogs::remember_selected_paths(&second.app, std::slice::from_ref(&new_media));
    assert_eq!(menu_rows(&first.app).row_count(), 2);
    assert_eq!(
        welcome.get_recent_documents().row_data(0).unwrap().title,
        "second.mkv"
    );
    let third = directory.join("third.mkv");
    std::fs::write(&third, b"third")?;
    welcome.set_selection_index(0);
    crate::ui_dialogs::remember_selected_paths(
        &second.app,
        &[third.to_string_lossy().into_owned()],
    );
    assert_eq!(welcome.get_selection_index(), 1);
    assert_eq!(
        welcome
            .get_recent_documents()
            .row_data(1)
            .unwrap()
            .token
            .as_str(),
        new_media
    );
    let alias: String = url::Url::from_file_path(&new_media)
        .map_err(|()| "Could not make a file URL for the selected item")?
        .into();
    crate::ui_dialogs::remember_selected_paths(&second.app, std::slice::from_ref(&alias));
    assert_eq!(welcome.get_selection_index(), 0);
    assert_eq!(menu_rows(&second.app).row_count(), 3);
    assert_eq!(
        welcome.get_recent_documents().row_data(0).unwrap().token,
        alias.as_str()
    );
    let saved = crate::preference_load::read_valid(&path)?.ok_or("Missing recent preferences")?;
    assert_eq!(saved.recent_open_documents.len(), 3);
    assert_eq!(saved.recent_open_documents[0].path, alias);
    first
        .app
        .global::<PlayerMenuActions>()
        .invoke_clear_open_recent();
    assert_eq!(menu_rows(&second.app).row_count(), 0);
    assert_eq!(welcome.get_recent_media().row_count(), 1);
    first
        .app
        .invoke_open_recent(new_media.as_str().into(), false);
    first.expect_idle();

    let paused = |id, generation, filename, position| Playback {
        generation,
        phase: riina_core::Phase::Paused,
        position: Some(position),
        playlist: vec![riina_core::PlaylistEntry {
            id,
            filename,
            current: true,
            playing: true,
            title: None,
        }]
        .into(),
        ..Default::default()
    };
    second.publish(paused(1, 1, old_media, 12.0))?;
    let state = &first.session.preference_state;
    let clear = state.history.clear_hook(
        path.clone(),
        state.recent.activity.clone(),
        application.history.clone(),
    );
    assert_eq!(clear()?, 1);
    assert_eq!(welcome.get_recent_media().row_count(), 0);
    assert_eq!(menu_rows(&second.app).row_count(), 0);
    second.session.save(&second.app)?;
    let saved = Preferences::parse(&std::fs::read_to_string(&path)?)?;
    assert_eq!(saved.recent_resume_revision, 1);
    assert!(saved.recent_media.is_empty());
    assert!(saved.recent_open_documents.is_empty());

    second.publish(Playback {
        generation: 2,
        phase: riina_core::Phase::Paused,
        ..Default::default()
    })?;
    second.publish(paused(2, 2, new_media.clone(), 4.0))?;
    assert_eq!(menu_rows(&first.app).row_count(), 1);
    second.session.save(&second.app)?;
    let saved = Preferences::parse(&std::fs::read_to_string(&path)?)?;
    assert_eq!(
        saved.recent_media.first().map(|media| media.path.as_str()),
        Some(new_media.as_str())
    );
    await_welcome_resume(&welcome, &new_media)?;
    assert_eq!(welcome.get_recent_documents().row_count(), 0);
    Ok(())
}

fn await_welcome_resume(
    welcome: &WelcomeWindow,
    reference: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if welcome
            .get_recent_media()
            .row_data(0)
            .is_some_and(|row| row.token.as_str() == reference)
        {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err("The Welcome resume check did not reach the current file".into());
        }
        drain_observations()?;
        std::thread::sleep(Duration::from_millis(1));
    }
}
