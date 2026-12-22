use super::*;
use riina_test_support::{TempDir, run_isolated_test};
use slint::winit_030::WinitWindowAccessor;
use std::time::Duration;

#[test]
fn duplicate_selection_reuses_a_player_before_its_host_exists()
-> Result<(), Box<dyn std::error::Error>> {
    const WORKER: &str = "RIINA_TEST_PENDING_WINDOWS_PLAYER";
    if std::env::var_os(WORKER).is_some() {
        return exercise_pending_duplicate();
    }
    let profile = TempDir::new("pending-windows-player")?;
    run_isolated_test(
        module_path!(),
        "duplicate_selection_reuses_a_player_before_its_host_exists",
        Duration::from_secs(8),
        |command| {
            command.env(WORKER, "1").env("LOCALAPPDATA", profile.path());
        },
    )?;
    Ok(())
}

fn exercise_pending_duplicate() -> Result<(), Box<dyn std::error::Error>> {
    let application = Rc::new(Application::new()?);
    let source = PlayerWindow::new()?;
    let reference = "https://example.test/paused%20clip.avi";
    let media = || InitialMedia {
        files: vec![reference.into()],
        ..Default::default()
    };

    // Both requests run before the event loop realizes either native window.
    application.open(&source, media(), reference)?;
    let target = application.players.borrow()[0].clone();
    assert!(!target.host.window().has_winit_window());
    assert!(!target.focus_on_realization.get());

    application.open(&source, media(), reference)?;
    let players = application.players.borrow();
    assert_eq!(players.len(), 1);
    assert!(Rc::ptr_eq(&target, &players[0]));
    assert!(!target.host.window().has_winit_window());
    assert!(target.focus_on_realization.get());
    drop(players);

    application.finish();
    Ok(())
}

#[test]
fn delivered_files_open_once_in_separate_windows() -> Result<(), Box<dyn std::error::Error>> {
    const WORKER: &str = "RIINA_TEST_DELIVERED_DOCUMENTS";
    if std::env::var_os(WORKER).is_some() {
        return exercise_delivered_documents();
    }
    let profile = TempDir::new("delivered-documents")?;
    run_isolated_test(
        module_path!(),
        "delivered_files_open_once_in_separate_windows",
        Duration::from_secs(8),
        |command| {
            command.env(WORKER, "1").env("LOCALAPPDATA", profile.path());
        },
    )?;
    Ok(())
}

fn exercise_delivered_documents() -> Result<(), Box<dyn std::error::Error>> {
    let application = Rc::new(Application::new()?);
    let references = [
        "https://example.test/first.avi",
        "https://example.test/second.avi",
    ];
    let selections = media_open::prepare_application_documents(
        references.map(str::to_owned).to_vec(),
        &Preferences::default(),
        true,
    )
    .map_err(|_| "The selection was rejected")?;
    assert_eq!(selections.len(), 2);
    for selection in selections {
        application.open_selection(selection)?;
    }
    // Opening a file again brings its window forward once Windows creates it.
    application.players.borrow()[0]
        .focus_on_realization
        .set(false);
    for selection in media_open::prepare_application_documents(
        vec![references[0].to_owned()],
        &Preferences::default(),
        true,
    )
    .map_err(|_| "The selection was rejected")?
    {
        application.open_selection(selection)?;
    }
    let players = application.players.borrow();
    let opened = players
        .iter()
        .map(|player| player.current_media())
        .collect::<Vec<_>>();
    assert_eq!(
        opened,
        references.map(|reference| Some(reference.to_owned()))
    );
    assert!(
        players
            .iter()
            .all(|player| player.focus_on_realization.get())
    );
    drop(players);
    application.finish();
    Ok(())
}
