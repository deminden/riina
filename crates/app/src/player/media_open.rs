//! Filesystem preparation never runs inside a rendering callback or GUI event.
mod desktop_drop;
mod error;
mod routing;
mod selection;

use super::{player_ui::ObserverId, playlist_edits, surface::PlayerDisplay};
use crate::{PlayerWindow, file_selection};
pub(crate) use desktop_drop::dropped;
pub(crate) use error::MediaOpenError;
use riina_core::Command;
use riina_mpv::CommandSender;
pub(in crate::player) use routing::PlayerSelection;
pub(crate) use routing::duplicate_player;
use routing::prepare_new_players;
#[cfg(target_os = "macos")]
pub(crate) use selection::open_in_current_player;
pub(super) use selection::playlist_in_new_player;
#[cfg(all(test, not(any(target_os = "linux", target_os = "macos"))))]
use selection::prepare_application_documents;
pub(crate) use selection::{SelectionDisplay, file_dialog_selection};
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) use selection::{SelectionFailure, prepare_application_documents, prepared_documents};
use selection::{SelectionSource, open_new_players, selection_at, startup_selection};
#[cfg(test)]
use selection::{prepare_explicit_player, prepare_selection};
use slint::{Model, SharedString};
use std::ffi::OsString;

pub(crate) fn apply_manual_open_repeat(
    app: &PlayerWindow,
    sender: &CommandSender,
) -> Result<(), MediaOpenError> {
    if let Some(command) = manual_open_repeat_command(
        app.player_preferences().get_auto_repeat(),
        app.player_preferences().get_default_repeat_mode_index(),
    )? {
        sender.send(command)?;
    }
    Ok(())
}

fn manual_open_repeat_command(
    enabled: bool,
    mode_index: i32,
) -> Result<Option<Command>, MediaOpenError> {
    if !enabled {
        return Ok(None);
    }
    let mode = riina_core::DefaultRepeatMode::from_index(mode_index).ok_or(
        MediaOpenError::Rejected("The saved default repeat mode is invalid"),
    )?;
    Ok(Some(Command::SetLoopMode(mode.loop_mode())))
}

pub(crate) fn history_playlist(
    app: &PlayerWindow,
    display: &PlayerDisplay,
    paths: Vec<String>,
    sender: CommandSender,
) -> Result<(), MediaOpenError> {
    display.reveal(app)?;
    display.focus(app);
    selection_at(
        app,
        paths,
        None,
        sender,
        SelectionSource::ExplicitPlaylist,
        ObserverId::for_window(app),
        None,
    );
    Ok(())
}

pub(crate) fn history_entry(
    app: &PlayerWindow,
    display: &PlayerDisplay,
    path: &str,
    sender: CommandSender,
) -> Result<(), MediaOpenError> {
    // The history row is a cached display. Load normally so mpv applies its
    // current saved position and resume preference for the destination player.
    display.reveal(app)?;
    display.focus(app);
    let observer = ObserverId::for_window(app);
    if let Ok(address) = validate_url(path)
        && let Some(opening) = observer.and_then(ObserverId::open_url)
    {
        return opening
            .open_initial_stream(app, &sender, address, None)
            .map_err(|error| MediaOpenError::OpenUrl(error.to_string()));
    }
    selection_at(
        app,
        vec![path.to_owned()],
        None,
        sender,
        SelectionSource::Replace,
        observer,
        None,
    );
    Ok(())
}

fn open_player(
    app: &PlayerWindow,
    paths: &[String],
    duplicate_reference: Option<&str>,
    resume_position: Option<f64>,
    explicit_playlist: bool,
) -> Result<(), MediaOpenError> {
    if paths.is_empty() {
        return Ok(());
    }
    if !app.get_player_manager_ready() {
        return Err("The player window is unavailable".into());
    }
    crate::diagnostics::notice(app, "Opening in a new player…");
    app.invoke_open_player_requested(
        riina_ui::row_model(
            paths
                .iter()
                .map(|path| SharedString::from(path.as_str()))
                .collect::<Vec<_>>(),
        ),
        duplicate_reference.unwrap_or_default().into(),
        resume_position.map_or(-1.0, |position| position as f32),
        explicit_playlist,
    );
    Ok(())
}

pub(crate) fn same_media(left: &str, right: &str) -> bool {
    if left == right {
        return true;
    }
    if left.contains("://") || right.contains("://") {
        return false;
    }
    std::path::Path::new(left)
        .canonicalize()
        .ok()
        .zip(std::path::Path::new(right).canonicalize().ok())
        .is_some_and(|(left, right)| left == right)
}

pub(crate) fn current_media(app: &PlayerWindow) -> Option<String> {
    if !app.get_player_manager_ready() {
        return None;
    }
    if let Some(reference) = ObserverId::for_window(app).and_then(ObserverId::opening_reference) {
        return Some(reference);
    }
    app.catalog_state()
        .get_playlist()
        .iter()
        .find(|row| row.playing)
        .map(|row| row.path.to_string())
}

pub(crate) fn has_playlist(app: &PlayerWindow) -> bool {
    app.catalog_state().get_playlist().row_count() > 0
}

fn preferences_for_open() -> Result<riina_core::Preferences, MediaOpenError> {
    let preferences_path =
        crate::platform::preferences_path().map_err(MediaOpenError::Preferences)?;
    crate::preference_load::read_valid(&preferences_path)
        .map(Option::unwrap_or_default)
        .map_err(MediaOpenError::Preferences)
}

fn resume_in_separate_player(
    app: &PlayerWindow,
    path: &str,
    position: f64,
) -> Result<bool, MediaOpenError> {
    if !has_playlist(app) || !preferences_for_open()?.allow_multiple_windows {
        return Ok(false);
    }
    open_player(app, &[path.to_owned()], Some(path), Some(position), false)?;
    Ok(true)
}

pub(crate) fn stream_in_new_player(
    app: &PlayerWindow,
    alternative: bool,
) -> Result<bool, MediaOpenError> {
    Ok(has_playlist(app) && (preferences_for_open()?.allow_multiple_windows != alternative))
}

pub(crate) struct WelcomeDrop {
    command: Command,
    new_players: Vec<PlayerSelection>,
}

impl WelcomeDrop {
    pub(crate) fn prepare(
        paths: Vec<OsString>,
        preferences: &riina_core::Preferences,
        cancelled: impl Fn() -> bool,
    ) -> Result<Self, MediaOpenError> {
        let paths = paths
            .into_iter()
            .map(OsString::into_string)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| MediaOpenError::Rejected("A media path contains invalid Unicode"))?;
        if preferences.allow_multiple_windows {
            let mut players = prepare_new_players(paths, preferences, cancelled)?.into_iter();
            let first = players
                .next()
                .ok_or("Drop a playable file or folder to open it.")?;
            return Ok(Self {
                command: Command::OpenFiles(first.paths),
                new_players: players.collect(),
            });
        }
        let paths = file_selection::prepare_cancellable(paths, true, cancelled)?;
        if paths.is_empty() {
            return Err("Drop a playable file or folder to open it.".into());
        }
        Ok(Self {
            command: Command::OpenFiles(paths),
            new_players: Vec::new(),
        })
    }

    pub(crate) fn open(self, app: &PlayerWindow, sender: &CommandSender) {
        crate::diagnostics::notice(app, "Opening…");
        let result = (|| {
            open_prepared_command(
                app,
                sender,
                self.command,
                ObserverId::for_window(app),
                app.get_media_request_generation(),
            )?;
            open_new_players(app, self.new_players)?;
            Ok::<(), String>(())
        })();
        if let Err(error) = result {
            crate::diagnostics::notice(app, error);
        }
    }
}

pub(super) fn startup_at(
    app: &PlayerWindow,
    media: crate::player_ui::InitialMedia,
    sender: CommandSender,
    observer: ObserverId,
) {
    let grouped_stream = media.managed.is_none().then_some(observer);
    startup_selection(
        app,
        media.files,
        media.resume_position,
        sender,
        if media.managed.is_some() {
            SelectionSource::Plugin
        } else if media.launch.shuffle {
            SelectionSource::StartupShuffled
        } else if media.explicit_playlist {
            SelectionSource::ExplicitPlaylist
        } else {
            SelectionSource::Replace
        },
        grouped_stream,
    );
}

pub(crate) fn startup_stdin(app: &PlayerWindow, sender: &CommandSender) {
    invalidate(app);
    crate::diagnostics::notice(app, "Opening…");
    if let Err(error) = sender.send(Command::Load("-".into())) {
        crate::diagnostics::report(app, error);
    }
}

pub fn resume(app: &PlayerWindow, media: riina_core::RecentMedia, sender: CommandSender) {
    match resume_in_separate_player(app, &media.path, media.position) {
        Ok(true) => return,
        Ok(false) => {}
        Err(error) => {
            crate::diagnostics::notice(app, error.to_string());
            return;
        }
    }
    invalidate(app);
    crate::diagnostics::notice(app, "Resuming…");
    if let Err(error) = sender.send(Command::LoadAtPosition {
        path: media.path,
        position: media.position,
    }) {
        crate::diagnostics::report(app, error);
    } else if let Err(error) = apply_manual_open_repeat(app, &sender) {
        crate::diagnostics::notice(app, error.to_string());
    }
}

pub fn open_recent(
    app: &PlayerWindow,
    media: riina_core::RecentMedia,
    resume_last_position: bool,
    sender: CommandSender,
) {
    if resume_last_position && !file_selection::is_shortcut_reference(&media.path) {
        resume(app, media, sender);
    } else {
        // Recent documents retain the original selection, including folders and aliases.
        file_dialog_selection(app, vec![media.path], false, sender, None);
    }
}

pub fn validate_url(value: &str) -> Result<&str, riina_core::media_reference::NetworkUrlError> {
    riina_core::media_reference::validate_network_url(value)
}

pub fn invalidate(app: &PlayerWindow) -> i32 {
    if let Some(observer) = ObserverId::for_window(app) {
        observer.cancel_discovery();
        observer.supersede_media();
    }
    playlist_edits::retire_media(app);
    let generation = app.get_media_request_generation().wrapping_add(1);
    app.set_media_request_generation(generation);
    generation
}

pub(crate) fn track_stream_attempt(app: &PlayerWindow, attempt: u64) {
    if let Some(observer) = ObserverId::for_window(app) {
        observer.track_stream_attempt(attempt);
    }
}

pub(crate) fn begin_stream_dispatch(
    app: &PlayerWindow,
    address: &str,
    attempt: riina_mpv::StreamAttempt,
) {
    if let Some(observer) = ObserverId::for_window(app) {
        observer.dispatch_open(address, Some(attempt));
    }
}

pub(super) fn stop_command(app: &PlayerWindow) -> Command {
    let request = invalidate(app).cast_unsigned();
    if let Some(observer) = ObserverId::for_window(app) {
        observer.arm_idle_after_stop(request);
    }
    Command::Stop(Some(request))
}

fn open_prepared_command(
    app: &PlayerWindow,
    sender: &CommandSender,
    command: Command,
    grouped_stream: Option<ObserverId>,
    generation: i32,
) -> Result<(), MediaOpenError> {
    if let Some(GroupedStream {
        address,
        following,
        explicit,
    }) = grouped_stream_paths(&command)
        && let Some(opening) = grouped_stream.and_then(ObserverId::open_url)
    {
        opening
            .open_initial_playlist(app, sender, address, following, explicit, generation)
            .map_err(|error| MediaOpenError::OpenUrl(error.to_string()))
    } else {
        let observer = ObserverId::for_window(app);
        if let Some(observer) = observer {
            match &command {
                Command::OpenFiles(paths) | Command::OpenPlaylist(paths) => {
                    if let Some(path) = paths.first() {
                        observer.dispatch_open(path, None);
                    }
                }
                Command::LoadAtPosition { path, .. } => observer.dispatch_open(path, None),
                _ => observer.prepare_open(None),
            }
        }
        if let Err(error) = sender.send(command) {
            if let Some(observer) = observer {
                observer.prepare_open(None);
            }
            return Err(error.into());
        }
        apply_manual_open_repeat(app, sender)
    }
}

/// A stream address opened with the files that follow it in one selection.
struct GroupedStream<'a> {
    address: &'a str,
    following: &'a [String],
    /// Whether the selection was opened as an explicit playlist.
    explicit: bool,
}

fn grouped_stream_paths(command: &Command) -> Option<GroupedStream<'_>> {
    let paths = match command {
        Command::OpenFiles(paths) | Command::OpenPlaylist(paths) => paths,
        _ => return None,
    };
    let (address, following) = paths.split_first()?;
    let stream = validate_url(address).ok()?;
    Some(GroupedStream {
        address: stream,
        following,
        explicit: matches!(command, Command::OpenPlaylist(_)),
    })
}

#[cfg(test)]
mod tests {
    use super::{manual_open_repeat_command, validate_url};
    use riina_core::{Command, LoopMode};

    #[test]
    fn new_player_requests_require_a_live_manager_and_keep_the_media_intent()
    -> Result<(), Box<dyn std::error::Error>> {
        use super::open_player;
        use slint::Model;
        use std::{cell::RefCell, rc::Rc};

        i_slint_backend_testing::init_no_event_loop();
        let app = crate::PlayerWindow::new()?;
        let requests = Rc::new(RefCell::new(Vec::new()));
        let delivered = requests.clone();
        app.on_open_player_requested(move |paths, reference, position, explicit_playlist| {
            delivered.borrow_mut().push((
                paths
                    .iter()
                    .map(|path| path.to_string())
                    .collect::<Vec<_>>(),
                reference.to_string(),
                position,
                explicit_playlist,
            ));
        });
        let paths = ["First Clip.mkv".to_owned(), "字幕.mkv".to_owned()];

        assert!(open_player(&app, &paths[..1], Some(&paths[0]), Some(3.5), false).is_err());
        assert!(requests.borrow().is_empty());

        app.set_player_manager_ready(true);
        open_player(&app, &paths[..1], Some(&paths[0]), Some(3.5), false)?;
        open_player(&app, &paths, None, None, true)?;

        app.set_player_manager_ready(false);
        assert!(open_player(&app, &paths, None, None, true).is_err());
        assert_eq!(
            *requests.borrow(),
            [
                (vec![paths[0].clone()], paths[0].clone(), 3.5, false),
                (paths.to_vec(), String::new(), -1.0, true),
            ]
        );
        Ok(())
    }

    #[test]
    fn windowless_document_opens_follow_the_destination_and_grouping_preferences() {
        let files = || vec!["clip10.avi".into(), "clip2.avi".into()];
        let paths = |preferences: &riina_core::Preferences, new_player| {
            super::prepare_application_documents(files(), preferences, new_player)
                .unwrap()
                .into_iter()
                .map(|media| media.paths)
                .collect::<Vec<_>>()
        };
        let mut preferences = riina_core::Preferences::default();
        let separate_plans =
            super::prepare_application_documents(files(), &preferences, true).unwrap();
        assert_eq!(
            separate_plans[0].duplicate_reference.as_deref(),
            Some("clip10.avi")
        );
        let current_plans =
            super::prepare_application_documents(files(), &preferences, false).unwrap();
        assert_eq!(current_plans[0].duplicate_reference, None);

        let grouped = [vec!["clip2.avi", "clip10.avi"]];
        let separate = [vec!["clip10.avi"], vec!["clip2.avi"]];
        assert_eq!(paths(&preferences, true), separate);
        assert_eq!(paths(&preferences, false), grouped);
        preferences.group_simultaneous_opens_in_playlist = true;
        assert_eq!(paths(&preferences, true), grouped);
        for new_player in [false, true] {
            assert!(matches!(
                super::prepare_application_documents(
                    vec!["captions.srt".into()],
                    &preferences,
                    new_player,
                ),
                Err(super::selection::SelectionFailure::Empty)
            ));
            let mixed = super::prepare_application_documents(
                vec!["captions.srt".into(), "clip.avi".into()],
                &preferences,
                new_player,
            )
            .unwrap();
            assert_eq!(mixed.len(), 1);
            assert_eq!(mixed[0].paths, ["clip.avi"]);
        }
    }

    #[test]
    fn grouped_startup_tracks_only_an_open_with_a_network_lead() {
        use super::{SelectionSource, grouped_stream_paths, prepare_selection};

        let address = "https://media.example/opening.avi";
        let second = "https://media.example/closing.avi";
        let prepared = prepare_selection(
            vec![
                address.into(),
                "part10.avi".into(),
                "part2.avi".into(),
                second.into(),
            ],
            None,
            SelectionSource::ExplicitPlaylist,
            || false,
        )
        .unwrap();
        let super::GroupedStream {
            address: first,
            following,
            explicit,
        } = grouped_stream_paths(&prepared).unwrap();
        assert_eq!(first, address);
        assert_eq!(following, ["part2.avi", "part10.avi", second]);
        assert!(explicit);
        let local_first = vec!["local.avi".into(), address.into()];
        assert!(grouped_stream_paths(&Command::OpenFiles(local_first.clone())).is_none());
        assert!(grouped_stream_paths(&Command::OpenShuffledPlaylist(local_first)).is_none());
        assert!(grouped_stream_paths(&Command::AppendFiles(vec![address.into()])).is_none());
    }

    #[test]
    fn history_actions_keep_the_selection_in_one_explicit_playlist() {
        use super::{SelectionSource, prepare_explicit_player, prepare_selection};

        let paths = vec!["clip10.mkv".into(), "clip2.mkv".into()];
        let expected = ["clip2.mkv", "clip10.mkv"];
        let current = prepare_selection(
            paths.clone(),
            None,
            SelectionSource::ExplicitPlaylist,
            || false,
        );
        assert!(matches!(current, Ok(Command::OpenPlaylist(paths)) if paths == expected));

        let new = prepare_explicit_player(paths, || false).unwrap();
        let [player] = new.as_slice() else {
            panic!("History opens one player")
        };
        assert_eq!(player.paths, expected);
        assert!(player.explicit_playlist);
        assert!(player.duplicate_reference.is_none());
    }

    #[test]
    fn welcome_drops_route_plain_media_through_the_window_preferences() {
        use super::WelcomeDrop;
        use riina_core::Preferences;

        let paths = || vec!["a.mkv".into(), "b.mkv".into()];
        let mut prefs = Preferences {
            allow_multiple_windows: true,
            group_simultaneous_opens_in_playlist: false,
            ..Preferences::default()
        };
        let split = WelcomeDrop::prepare(paths(), &prefs, || false).unwrap();
        assert_eq!(split.command, Command::OpenFiles(vec!["a.mkv".into()]));
        assert_eq!(split.new_players.len(), 1);
        assert_eq!(split.new_players[0].paths, ["b.mkv"]);

        prefs.group_simultaneous_opens_in_playlist = true;
        let grouped = WelcomeDrop::prepare(paths(), &prefs, || false).unwrap();
        assert_eq!(
            grouped.command,
            Command::OpenFiles(vec!["a.mkv".into(), "b.mkv".into()])
        );
        assert!(grouped.new_players.is_empty());

        prefs.allow_multiple_windows = false;
        prefs.group_simultaneous_opens_in_playlist = false;
        let single_player = WelcomeDrop::prepare(paths(), &prefs, || false).unwrap();
        assert_eq!(single_player.command, grouped.command);
        assert!(single_player.new_players.is_empty());
    }

    #[test]
    fn welcome_drops_require_playable_media_even_when_subtitles_are_present() {
        use super::WelcomeDrop;
        use riina_core::Preferences;

        let prefs = Preferences {
            allow_multiple_windows: true,
            ..Preferences::default()
        };
        assert!(WelcomeDrop::prepare(vec!["subtitles.srt".into()], &prefs, || false).is_err());
        let mixed = WelcomeDrop::prepare(
            vec!["a.mkv".into(), "b.mkv".into(), "subtitles.srt".into()],
            &prefs,
            || false,
        )
        .unwrap();
        assert_eq!(mixed.command, Command::OpenFiles(vec!["a.mkv".into()]));
        assert_eq!(mixed.new_players.len(), 1);
        assert_eq!(mixed.new_players[0].paths, ["b.mkv"]);
    }

    #[test]
    fn cancelled_welcome_and_explicit_playlist_opens_discard_partial_preparation() {
        use super::{WelcomeDrop, prepare_explicit_player};
        use riina_core::Preferences;
        use std::cell::Cell;

        for separate in [false, true] {
            let prefs = Preferences {
                allow_multiple_windows: separate,
                ..Preferences::default()
            };
            let calls = Cell::new(0);
            let drop = WelcomeDrop::prepare(
                vec!["first.mkv".into(), "second.avi".into()],
                &prefs,
                || calls.replace(calls.get() + 1) != 0,
            );
            assert!(
                matches!(drop, Err(message) if message.to_string() == "Media selection was cancelled")
            );
        }
        let calls = Cell::new(0);
        let open = prepare_explicit_player(vec!["first.mkv".into(), "second.avi".into()], || {
            calls.replace(calls.get() + 1) != 0
        });
        assert!(
            matches!(open, Err(message) if message.to_string() == "Media selection was cancelled")
        );
    }

    #[test]
    fn a_closed_file_picker_owner_does_not_begin_a_separate_open() {
        use super::file_dialog_selection;

        i_slint_backend_testing::init_no_event_loop();
        let app = crate::PlayerWindow::new().unwrap();
        app.set_player_manager_ready(false);
        crate::diagnostics::notice(&app, "Closing");
        app.player_preferences().set_open_in_new_player(true);
        let (sender, engine) = riina_mpv::CommandSender::recording(2);

        file_dialog_selection(&app, vec!["replacement.avi".into()], false, sender, None);

        assert_eq!(app.get_status(), "Closing");
        assert!(engine.commands.try_recv().is_err());
    }

    #[test]
    fn manual_open_repeat_is_opt_in() {
        assert_eq!(
            manual_open_repeat_command(false, 0).map_err(|error| error.to_string()),
            Ok(None)
        );
    }

    #[test]
    fn manual_open_repeat_maps_the_selected_loop_mode() {
        assert_eq!(
            manual_open_repeat_command(true, 0).map_err(|error| error.to_string()),
            Ok(Some(Command::SetLoopMode(LoopMode::Playlist)))
        );
        assert_eq!(
            manual_open_repeat_command(true, 1).map_err(|error| error.to_string()),
            Ok(Some(Command::SetLoopMode(LoopMode::File)))
        );
    }

    #[test]
    fn invalid_manual_repeat_mode_is_rejected_only_when_enabled() {
        assert!(manual_open_repeat_command(false, 99).is_ok());
        assert!(manual_open_repeat_command(true, 99).is_err());
    }

    #[test]
    fn accepts_only_absolute_network_media_urls() {
        assert_eq!(
            validate_url(" https://example.test/movie.mkv ").unwrap(),
            "https://example.test/movie.mkv"
        );
        assert_eq!(
            validate_url("RTSP://camera.test/live").unwrap(),
            "RTSP://camera.test/live"
        );
        for rejected in [
            "",
            "movie.mkv",
            "file:///movie.mkv",
            "https://",
            "https://bad host/x",
            "https://x\0y",
        ] {
            assert!(validate_url(rejected).is_err(), "accepted {rejected:?}");
        }
    }
}
