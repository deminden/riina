use super::*;
use riina_core::Preferences;
use std::path::PathBuf;

mod transactions;

struct TestPath {
    file: PathBuf,
    _directory: riina_test_support::TempDir,
}

impl TestPath {
    fn new() -> Self {
        let directory = riina_test_support::TempDir::new("preferences-window").unwrap();
        Self {
            file: directory.path().join("preferences.json"),
            _directory: directory,
        }
    }

    fn read(&self) -> Preferences {
        Preferences::parse(&std::fs::read_to_string(&self.file).unwrap()).unwrap()
    }
}

fn windows() -> (PlayerWindow, PreferencesWindow) {
    i_slint_backend_testing::init_no_event_loop();
    (
        PlayerWindow::new().unwrap(),
        PreferencesWindow::new().unwrap(),
    )
}

/// Automatic switching, the playlist and the album art, in that order.
type MusicMode = [bool; 3];

fn stored_music_mode(preferences: &Preferences) -> MusicMode {
    [
        preferences.auto_switch_to_music_mode,
        preferences.music_mode_show_playlist,
        preferences.music_mode_show_album_art,
    ]
}

fn live_music_mode(app: &PlayerWindow) -> MusicMode {
    let state = app.music_mode_state();
    [
        state.get_auto_switch_to_music_mode(),
        state.get_music_mode_show_playlist(),
        state.get_music_mode_show_album_art(),
    ]
}

fn choose_music_mode(window: &PreferencesWindow, [switch, playlist, art]: MusicMode) {
    let settings = window.general_settings();
    settings.set_auto_switch_to_music_mode(switch);
    settings.set_music_mode_show_playlist(playlist);
    settings.set_music_mode_show_album_art(art);
}

#[test]
fn music_mode_choices_are_saved_immediately_and_can_return_to_defaults() {
    let (app, window) = windows();
    let path = TestPath::new();
    let initial = Preferences::default();
    let model = PreferenceModel::new(path.file.clone(), initial.clone());
    let defaults = stored_music_mode(&initial);
    for choices in [defaults.map(|choice| !choice), defaults] {
        choose_music_mode(&window, choices);
        save_preferences(&window, &app, &model, initial.clone()).unwrap();
        assert_eq!(stored_music_mode(&path.read()), choices);
        assert_eq!(live_music_mode(&app), choices);
    }
}

#[test]
fn failed_preferences_save_keeps_live_music_mode_choices_and_is_retryable() {
    let (app, window) = windows();
    let path = TestPath::new();
    let initial = Preferences::default();
    let model = PreferenceModel::new(path.file.clone(), initial.clone());
    // A directory in place of the preferences file reliably rejects the write.
    std::fs::create_dir_all(&path.file).unwrap();
    let defaults = stored_music_mode(&initial);
    let choices = defaults.map(|choice| !choice);
    choose_music_mode(&window, choices);
    assert!(save_preferences(&window, &app, &model, initial.clone()).is_err());
    assert_eq!(live_music_mode(&app), defaults);
    std::fs::remove_dir(&path.file).unwrap();
    save_preferences(&window, &app, &model, initial).unwrap();
    assert_eq!(stored_music_mode(&path.read()), choices);
    assert_eq!(live_music_mode(&app), choices);
}
