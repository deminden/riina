//! Prepare media off the UI thread and deliver the result to its owning player.
use super::MediaOpenError;
use super::{
    ObserverId, PlayerDisplay, PlayerSelection, file_selection, invalidate, open_player,
    open_prepared_command, playlist_edits, preferences_for_open, prepare_new_players,
};
use crate::PlayerWindow;
use riina_core::Command;
use riina_mpv::CommandSender;
use slint::ComponentHandle;
use std::{ffi::OsString, sync::atomic::Ordering};

pub(in crate::player) fn playlist_in_new_player(app: &PlayerWindow, paths: Vec<String>) {
    new_player_selection(app, paths, NewPlayerSource::Playlist);
}

#[derive(Clone, Copy)]
enum NewPlayerSource {
    Playlist,
    FileDialog,
}

fn new_player_selection(app: &PlayerWindow, paths: Vec<String>, source: NewPlayerSource) {
    if paths.is_empty() || !app.get_player_manager_ready() {
        return;
    }
    let file_dialog = matches!(source, NewPlayerSource::FileDialog);
    if paths
        .iter()
        .any(|path| path.is_empty() || path.contains('\0'))
    {
        report_selection_error(
            app,
            MediaOpenError::Rejected("The media selection contains an invalid reference").into(),
            file_dialog,
        );
        return;
    }
    app.control_actions().invoke_activity();
    crate::diagnostics::notice(app, "Preparing media for a new player…");
    let weak = app.as_weak();
    let cancellation = ObserverId::for_window(app)
        .map(ObserverId::begin_separate_preparation)
        .unwrap_or_default();
    let started = crate::background::spawn_named("new-player-media-discovery", move || {
        let cancelled = || cancellation.load(Ordering::Relaxed);
        let result = match source {
            NewPlayerSource::Playlist => prepare_explicit_player(paths, cancelled),
            NewPlayerSource::FileDialog => preferences_for_open()
                .and_then(|prefs| prepare_new_players(paths, &prefs, cancelled)),
        };
        // Fails only after the event loop has closed, when the update has no recipient.
        let _ = crate::background::to_ui(weak, move |app| {
            if cancellation.load(Ordering::Relaxed) || !app.get_player_manager_ready() {
                return;
            }
            match result {
                Ok(players) if players.is_empty() => {
                    report_selection_error(&app, SelectionFailure::Empty, file_dialog);
                }
                Ok(players) => {
                    if let Err(error) = open_new_players(&app, players) {
                        report_selection_error(&app, error.into(), file_dialog);
                    }
                }
                Err(error) => report_selection_error(&app, error.into(), file_dialog),
            }
        });
    });
    if let Err(error) = started {
        report_selection_error(app, MediaOpenError::Worker(error).into(), file_dialog);
    }
}

pub(super) fn prepare_explicit_player(
    paths: Vec<String>,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<PlayerSelection>, MediaOpenError> {
    let paths = file_selection::prepare_cancellable(paths, true, cancelled)?;
    Ok((!paths.is_empty())
        .then_some(PlayerSelection {
            paths,
            duplicate_reference: None,
            explicit_playlist: true,
        })
        .into_iter()
        .collect())
}

#[derive(Debug)]
pub(in crate::player) enum SelectionFailure {
    Empty,
    Other(MediaOpenError),
}

impl From<MediaOpenError> for SelectionFailure {
    fn from(error: MediaOpenError) -> Self {
        Self::Other(error)
    }
}

impl From<String> for SelectionFailure {
    fn from(detail: String) -> Self {
        Self::Other(MediaOpenError::Player(detail))
    }
}

fn report_selection_error(app: &PlayerWindow, error: SelectionFailure, file_dialog: bool) {
    match error {
        SelectionFailure::Empty if file_dialog => {
            app.invoke_file_selection_failed(riina_ui::FileSelectionError::Empty, "".into());
        }
        SelectionFailure::Empty => crate::diagnostics::notice(app, "No playable files were found"),
        SelectionFailure::Other(detail) if file_dialog => {
            app.invoke_file_selection_failed(
                riina_ui::FileSelectionError::Failed,
                detail.to_string().into(),
            );
        }
        SelectionFailure::Other(detail) => crate::diagnostics::notice(app, detail.to_string()),
    }
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(in crate::player) fn prepare_application_documents(
    paths: Vec<String>,
    preferences: &riina_core::Preferences,
    new_player: bool,
) -> Result<Vec<PlayerSelection>, SelectionFailure> {
    let players = if new_player {
        prepare_new_players(paths, preferences, || false)?
    } else {
        let paths = file_selection::prepare_cancellable(paths, true, || false)?;
        (!paths.is_empty())
            .then_some(PlayerSelection {
                paths,
                duplicate_reference: None,
                explicit_playlist: false,
            })
            .into_iter()
            .collect()
    };
    if players.is_empty() {
        Err(SelectionFailure::Empty)
    } else {
        Ok(players)
    }
}

pub(super) fn open_new_players(
    app: &PlayerWindow,
    players: impl IntoIterator<Item = PlayerSelection>,
) -> Result<(), MediaOpenError> {
    for player in players {
        open_player(
            app,
            &player.paths,
            player.duplicate_reference.as_deref(),
            None,
            player.explicit_playlist,
        )?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum SelectionSource {
    Replace,
    FileDialog,
    StartupShuffled,
    ExplicitPlaylist,
    Plugin,
}

pub(super) fn startup_selection(
    app: &PlayerWindow,
    paths: Vec<OsString>,
    resume_position: Option<f64>,
    sender: CommandSender,
    source: SelectionSource,
    grouped_stream: Option<ObserverId>,
) {
    let paths = paths
        .into_iter()
        .map(OsString::into_string)
        .collect::<Result<Vec<_>, _>>();
    match paths {
        Ok(paths) => selection_at(
            app,
            paths,
            resume_position,
            sender,
            source,
            grouped_stream,
            None,
        ),
        Err(_) => crate::diagnostics::notice(app, "A media path contains invalid Unicode"),
    }
}

pub(crate) fn file_dialog_selection(
    app: &PlayerWindow,
    paths: Vec<String>,
    alternative: bool,
    sender: CommandSender,
    display: Option<SelectionDisplay>,
) {
    if app.player_preferences().get_open_in_new_player() != alternative {
        // Leave the caller's playback and pending work alone. The manager
        // checks duplicates and reserves any idle player after preparation.
        new_player_selection(app, paths, NewPlayerSource::FileDialog);
        return;
    }
    selection_at(
        app,
        paths,
        None,
        sender,
        SelectionSource::FileDialog,
        ObserverId::for_window(app),
        display,
    );
}

pub(crate) struct SelectionDisplay {
    display: PlayerDisplay,
    #[cfg(target_os = "linux")]
    activation: Option<crate::platform::browser_activation::DesktopToken>,
}

impl From<PlayerDisplay> for SelectionDisplay {
    fn from(display: PlayerDisplay) -> Self {
        Self {
            display,
            #[cfg(target_os = "linux")]
            activation: None,
        }
    }
}

impl SelectionDisplay {
    #[cfg(target_os = "linux")]
    pub(crate) fn with_activation(
        mut self,
        activation: Option<crate::platform::browser_activation::DesktopToken>,
    ) -> Self {
        self.activation = activation;
        self
    }

    fn reveal(self, app: &PlayerWindow) -> Result<(), MediaOpenError> {
        self.display.reveal(app)?;
        self.display.focus(app);
        #[cfg(target_os = "linux")]
        if let Some(token) = self.activation {
            crate::platform::wayland_drop::activate_desktop_player(app, token);
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn open_in_current_player(
    app: &PlayerWindow,
    paths: Vec<String>,
    sender: CommandSender,
) {
    selection_at(
        app,
        paths,
        None,
        sender,
        SelectionSource::Replace,
        ObserverId::for_window(app),
        None,
    );
}

pub(super) fn selection_at(
    app: &PlayerWindow,
    paths: Vec<String>,
    resume_position: Option<f64>,
    sender: CommandSender,
    source: SelectionSource,
    grouped_stream: Option<ObserverId>,
    display: Option<SelectionDisplay>,
) {
    if paths.is_empty() {
        return;
    }
    let generation = invalidate(app);
    playlist_edits::hold_for_open(app);
    let observer = ObserverId::for_window(app);
    if let Some(observer) = observer
        && let [path] = paths.as_slice()
    {
        observer.prepare_open(Some(path));
    }
    let discovery = observer
        .map(ObserverId::begin_discovery)
        .unwrap_or_default();
    let delivery = discovery.clone();
    let weak = app.as_weak();
    let commands = sender.clone();
    let (ready, result) = tokio::sync::oneshot::channel();
    let file_dialog = matches!(source, SelectionSource::FileDialog);
    crate::diagnostics::notice(app, "Opening…");
    if let Err(error) = slint::spawn_local(async move {
        let prepared = result.await;
        let Some(app) = weak.upgrade() else { return };
        // A prepared result can arrive after this player has closed.
        if delivery.load(Ordering::Relaxed)
            || app.get_media_request_generation() != generation
            || (file_dialog && !app.get_player_manager_ready())
        {
            return;
        }
        let prepared = prepared
            .unwrap_or_else(|_| Err(MediaOpenError::Rejected("Could not prepare media").into()))
            .and_then(|command| {
                if let Some(display) = display {
                    display.reveal(&app)?;
                }
                Ok(command)
            });
        if prepared.is_err()
            && let Some(observer) = observer
        {
            observer.prepare_open(None);
        }
        let result = prepared.and_then(|command: Command| {
            open_prepared_command(&app, &commands, command, grouped_stream, generation)?;
            Ok(())
        });
        if let Err(error) = result {
            report_selection_error(&app, error, file_dialog);
        }
        if app.get_media_request_generation() == generation {
            playlist_edits::release_after_open(&app, &commands);
        }
    }) {
        if let Some(observer) = observer {
            observer.prepare_open(None);
        }
        report_selection_error(app, MediaOpenError::EventLoop(error).into(), file_dialog);
        playlist_edits::release_after_open(app, &sender);
        return;
    }
    if let Err(error) = crate::background::spawn_named("media-discovery", move || {
        let cancelled = || discovery.load(Ordering::Relaxed);
        let result = prepare_selection(paths, resume_position, source, cancelled);
        // The requester may have stopped waiting; the reply then has no recipient.
        let _ = ready.send(result);
    }) {
        // Dropping the sender wakes the UI task and releases queued additions.
        crate::diagnostics::warn!("Could not start media discovery: {error}");
    }
}

pub(super) fn prepare_selection(
    paths: Vec<String>,
    resume_position: Option<f64>,
    source: SelectionSource,
    cancelled: impl Fn() -> bool,
) -> Result<Command, SelectionFailure> {
    let paths = if matches!(source, SelectionSource::Plugin) {
        file_selection::prepare_plugin_sources(paths, cancelled)?
    } else {
        file_selection::prepare_cancellable(paths, true, cancelled)?
    };
    if paths.is_empty() {
        return Err(SelectionFailure::Empty);
    }
    let command = if matches!(source, SelectionSource::StartupShuffled) {
        Command::OpenShuffledPlaylist(paths)
    } else if matches!(source, SelectionSource::ExplicitPlaylist) {
        Command::OpenPlaylist(paths)
    } else if let Some(position) =
        resume_position.filter(|value| value.is_finite() && *value >= 0.0)
        && let [path] = paths.as_slice()
    {
        Command::LoadAtPosition {
            path: path.clone(),
            position,
        }
    } else {
        Command::OpenFiles(paths)
    };
    Ok(command)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(in crate::player) fn prepared_documents(
    app: &PlayerWindow,
    paths: Vec<String>,
    sender: &CommandSender,
) -> Result<(), MediaOpenError> {
    let generation = invalidate(app);
    crate::diagnostics::notice(app, "Opening…");
    open_prepared_command(
        app,
        sender,
        Command::OpenFiles(paths),
        ObserverId::for_window(app),
        generation,
    )
}
