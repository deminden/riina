use super::{Command, Harness, PlayerMenuActions, Preferences};
use riina_core::RecentMedia;
use slint::ComponentHandle;
use std::{path::Path, sync::mpsc::TryRecvError, time::Duration};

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
