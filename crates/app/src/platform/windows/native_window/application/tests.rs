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
