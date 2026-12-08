//! Runs the player-owned plugin entries and their command queue.
use super::PluginHostError;

mod events;

use super::{
    GlobalHandle, HOST_COMMAND_CAPACITY, HOST_EVENT_POLL_INTERVAL, PackageChange,
    PlayerPluginRoute, PlayerPort, PluginCommand, PluginHostMessage,
    catalog::{enabled_packages, load_grants},
    record,
};
use crate::{
    plugin_files::PluginPlayerFileContext,
    plugin_runtime::{PluginRuntimeSession, PluginUi},
};
use events::{
    broadcast_player_event, deliver_activation_events, deliver_window_loaded, deliver_window_modes,
    flush_closing_sessions, pump_session_events, update_player_sessions,
};
use riina_core::plugin::Manifest;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PluginInstanceKey {
    pub(super) identifier: String,
}

impl PluginInstanceKey {
    fn player(identifier: &str) -> Self {
        Self {
            identifier: identifier.to_owned(),
        }
    }
}

pub(super) fn run_host(
    paths: PluginHostPaths,
    initial_player_context: PluginPlayerFileContext,
    commands: mpsc::Receiver<PluginCommand>,
) {
    let port = &paths.port;
    let messages = port.messages.clone();
    let mut state = HostState::default();
    let mut player_context = initial_player_context;
    let mut window_loaded = false;
    let mut activation_context = player_context.clone();
    let mut deferred = Vec::new();
    // New entries start with the current read state. Keep the input commands
    // as well so their events can reach the listeners registered by startup.
    for command in commands.try_iter().take(HOST_COMMAND_CAPACITY) {
        match &command {
            PluginCommand::Shutdown => return,
            PluginCommand::UpdatePlayerFileContext(context) => {
                activation_context.replace_playback_snapshot(context.clone());
            }
            PluginCommand::UpdateWindowProperties(properties) => {
                activation_context.set_core_window_properties(properties.clone());
            }
            _ => {}
        }
        deferred.push(command);
    }
    for plugin in enabled_packages(&paths.plugins_directory, &paths.enabled_path) {
        if !port.allows(&plugin.manifest.identifier) {
            continue;
        }
        let activated = paths
            .global
            .ensure(&plugin.manifest, &plugin.directory, port)
            .and_then(|()| {
                activate(
                    &plugin.manifest,
                    &plugin.directory,
                    state.running(&paths, &messages),
                    &activation_context,
                )
            });
        if let Err(error) = activated {
            record(&messages, PluginHostMessage::Status(error.to_string()));
        }
        pump_session_events(
            &paths,
            &messages,
            &state.sessions,
            &state.plugin_directories,
        );
    }
    for command in deferred {
        if handle_command(
            command,
            state.running(&paths, &messages),
            &mut player_context,
            &mut window_loaded,
        ) {
            return;
        }
    }

    loop {
        let active = !state.sessions.is_empty();
        port.activity
            .publish(active, || !riina_core::sync::lock(&messages).is_empty());
        // Without entry sessions there are no plugin timers or callbacks to drain.
        // Enabling, reloading and shutting down all arrive through the command queue.
        let command = if active {
            commands.recv_timeout(HOST_EVENT_POLL_INTERVAL)
        } else {
            commands
                .recv()
                .map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        match command {
            Ok(command) => {
                if handle_command(
                    command,
                    state.running(&paths, &messages),
                    &mut player_context,
                    &mut window_loaded,
                ) {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        pump_session_events(
            &paths,
            &messages,
            &state.sessions,
            &state.plugin_directories,
        );
    }
}

pub(super) struct PluginHostPaths {
    pub(super) ui: PluginUi,
    pub(super) plugins_directory: PathBuf,
    pub(super) permissions_path: PathBuf,
    pub(super) enabled_path: PathBuf,
    pub(super) player_mpv: Option<riina_mpv::CommandSender>,
    pub(super) global: GlobalHandle,
    pub(super) port: Arc<PlayerPort>,
}

pub(super) struct PluginDirectory {
    path: PathBuf,
    pub(super) name: String,
    subtitle_providers: Vec<riina_core::plugin::SubtitleProvider>,
}

/// The plugin sessions a player host owns and the directories they came from.
#[derive(Default)]
struct HostState {
    sessions: BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
    plugin_directories: BTreeMap<String, PluginDirectory>,
}

impl HostState {
    fn running<'a>(
        &'a mut self,
        paths: &'a PluginHostPaths,
        messages: &'a Arc<Mutex<Vec<PluginHostMessage>>>,
    ) -> Running<'a> {
        Running {
            paths,
            messages,
            sessions: &mut self.sessions,
            plugin_directories: &mut self.plugin_directories,
        }
    }
}

/// The player host's paths, message queue and running plugin sessions.
struct Running<'a> {
    paths: &'a PluginHostPaths,
    messages: &'a Arc<Mutex<Vec<PluginHostMessage>>>,
    sessions: &'a mut BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
    plugin_directories: &'a mut BTreeMap<String, PluginDirectory>,
}

fn handle_command(
    command: PluginCommand,
    running: Running<'_>,
    player_context: &mut PluginPlayerFileContext,
    window_loaded: &mut bool,
) -> bool {
    let Running {
        paths,
        messages,
        sessions,
        plugin_directories,
    } = running;
    match command {
        PluginCommand::AfterInitialPlugins(ready) => ready(),
        PluginCommand::Change(change, response) => {
            let result = match change.as_ref() {
                PackageChange::Enable(manifest, directory) => activate(
                    manifest,
                    directory,
                    Running {
                        paths,
                        messages,
                        sessions: &mut *sessions,
                        plugin_directories: &mut *plugin_directories,
                    },
                    player_context,
                )
                .map(|()| {
                    deliver_activation_events(
                        &manifest.identifier,
                        *window_loaded,
                        player_context,
                        messages,
                        sessions,
                    );
                }),
                PackageChange::Disable(identifier) | PackageChange::Suspend(identifier) => {
                    remove_plugin(identifier.clone(), messages, sessions, plugin_directories);
                    Ok(())
                }
                PackageChange::Reload(suspended) => {
                    reload_enabled_plugins(
                        Running {
                            paths,
                            messages,
                            sessions: &mut *sessions,
                            plugin_directories: &mut *plugin_directories,
                        },
                        player_context,
                        *window_loaded,
                        suspended,
                    );
                    Ok(())
                }
            };
            if let Err(error) = &result {
                record(messages, PluginHostMessage::Status(error.to_string()));
            }
            if let Some(response) = response {
                // The requester may have stopped waiting; the reply then has no recipient.
                let _ = response.try_send(result);
            }
        }
        PluginCommand::FromGlobal(identifier, name, data) => {
            if let Some(session) = sessions.get(&PluginInstanceKey::player(&identifier))
                && let Err(error) = session.deliver_plugin_message(name, data, None)
            {
                record(messages, PluginHostMessage::Status(error.to_string()));
            }
        }
        PluginCommand::GlobalMenu(message) => record(messages, message),
        PluginCommand::UpdatePlayerFileContext(context) => {
            let events = player_context.player_events_to(&context);
            player_context.replace_playback_snapshot(context);
            update_player_sessions(player_context, &events, messages, sessions);
        }
        PluginCommand::UpdateWindowProperties(properties) => {
            let events = player_context.window_events_to(&properties);
            player_context.set_core_window_properties(properties);
            update_player_sessions(player_context, &events, messages, sessions);
        }
        PluginCommand::WindowModes(changes) => {
            deliver_window_modes(changes, player_context, messages, sessions);
        }
        PluginCommand::WindowLoaded => {
            if !std::mem::replace(window_loaded, true) {
                for key in sessions.keys() {
                    deliver_window_loaded(&key.identifier, messages, sessions);
                }
            }
        }
        PluginCommand::PluginOverlayLoaded(route) => {
            if route
                .as_ref()
                .is_none_or(|route| player_plugin_session(sessions, route).is_some())
            {
                broadcast_player_event("iina.plugin-overlay-loaded", messages, sessions);
            }
        }
        PluginCommand::ThumbnailsReady => {
            broadcast_player_event("iina.thumbnails-ready", messages, sessions);
        }
        PluginCommand::MenuUpdate => {
            broadcast_player_event("iina.menu-update", messages, sessions);
        }
        PluginCommand::WindowWillClose(pending, response) => {
            deliver_window_modes(pending, player_context, messages, sessions);
            flush_closing_sessions(messages, sessions);
            // The caller can finish closing before the acknowledgement arrives.
            let _ = response.send(());
        }
        PluginCommand::DeliverOverlayMessage { route, name, data } => {
            if let Some(session) = player_plugin_session(sessions, &route)
                && let Err(error) = session.deliver_overlay_message(name, data)
            {
                record(messages, PluginHostMessage::Status(error.to_string()));
            }
        }
        PluginCommand::DeliverSidebarMessage { route, name, data } => {
            if let Some(session) = player_plugin_session(sessions, &route)
                && let Err(error) = session.deliver_sidebar_message(name, data)
            {
                record(messages, PluginHostMessage::Status(error.to_string()));
            }
        }
        PluginCommand::ActivatePluginMenuItem {
            identifier,
            item_id,
        } => activate_menu_item(&identifier, item_id, messages, sessions),
        PluginCommand::BuildPlaylistMenu(request) => {
            request.run(sessions, plugin_directories, &paths.enabled_path);
        }
        PluginCommand::RunSubtitleProvider(key, job) => {
            run_subtitle_provider(&key, job, sessions, plugin_directories);
        }
        PluginCommand::ActivatePlaylistMenuItem {
            request,
            identifier,
            item_id,
        } => {
            if let Some(session) = sessions.get(&PluginInstanceKey::player(&identifier)) {
                session.activate_playlist_menu_item(request, item_id);
            }
        }
        PluginCommand::Shutdown => return true,
    }
    false
}

fn run_subtitle_provider(
    key: &str,
    mut job: crate::plugin_runtime::subtitles::Job,
    sessions: &BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
    directories: &BTreeMap<String, PluginDirectory>,
) {
    if let Some((identifier, provider)) = key
        .strip_prefix("plugin:")
        .and_then(|key| key.split_once(':'))
        && directories.get(identifier).is_some_and(|directory| {
            directory
                .subtitle_providers
                .iter()
                .any(|entry| entry.id == provider)
        })
        && let Some(session) = sessions.get(&PluginInstanceKey::player(identifier))
    {
        if let crate::plugin_runtime::subtitles::Operation::Search {
            provider: requested,
            ..
        } = &mut job.operation
        {
            *requested = provider.to_owned();
        }
        session.run_subtitle_provider(job);
    } else {
        job.fail(crate::plugin_runtime::PluginRuntimeError::Rejected(
            "The selected subtitle provider is no longer available",
        ));
    }
}

fn activate_menu_item(
    identifier: &str,
    item_id: String,
    messages: &Mutex<Vec<PluginHostMessage>>,
    sessions: &BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
) {
    let key = PluginInstanceKey::player(identifier);
    if let Some(session) = sessions.get(&key)
        && let Err(error) = session.deliver_plugin_menu_action(item_id)
    {
        record(messages, PluginHostMessage::Status(error.to_string()));
    }
}

fn remove_plugin(
    identifier: String,
    messages: &Mutex<Vec<PluginHostMessage>>,
    sessions: &mut BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
    plugin_directories: &mut BTreeMap<String, PluginDirectory>,
) {
    sessions.retain(|key, _| key.identifier != identifier);
    plugin_directories.remove(&identifier);
    remove_plugin_ui(identifier, messages);
}

fn remove_plugin_ui(identifier: String, messages: &Mutex<Vec<PluginHostMessage>>) {
    record(
        messages,
        PluginHostMessage::RemoveOverlay(identifier.clone()),
    );
    record(
        messages,
        PluginHostMessage::RemoveSidebar(identifier.clone()),
    );
    record(messages, PluginHostMessage::RemovePluginMenu(identifier));
}

fn reload_enabled_plugins(
    running: Running<'_>,
    player_context: &PluginPlayerFileContext,
    window_loaded: bool,
    suspended: &BTreeSet<String>,
) {
    let Running {
        paths,
        messages,
        sessions,
        plugin_directories,
    } = running;
    let identifiers = sessions
        .keys()
        .map(|key| key.identifier.clone())
        .collect::<BTreeSet<_>>();
    sessions.clear();
    for identifier in identifiers {
        remove_plugin_ui(identifier, messages);
    }
    plugin_directories.clear();
    let mut succeeded = 0;
    for plugin in enabled_packages(&paths.plugins_directory, &paths.enabled_path) {
        if suspended.contains(&plugin.manifest.identifier) {
            continue;
        }
        match activate(
            &plugin.manifest,
            &plugin.directory,
            Running {
                paths,
                messages,
                sessions: &mut *sessions,
                plugin_directories: &mut *plugin_directories,
            },
            player_context,
        ) {
            Ok(()) => {
                succeeded += 1;
                deliver_activation_events(
                    &plugin.manifest.identifier,
                    window_loaded,
                    player_context,
                    messages,
                    sessions,
                );
                if player_context.media_playing()
                    && let Some(session) =
                        sessions.get(&PluginInstanceKey::player(&plugin.manifest.identifier))
                {
                    // Reload All replays the loaded signal without a URL and
                    // then the started signal while playback is active.
                    for name in ["iina.file-loaded", "iina.file-started"] {
                        if let Err(error) = session.deliver_event(name, None) {
                            record(messages, PluginHostMessage::Status(error.to_string()));
                        }
                    }
                }
            }
            Err(error) => record(messages, PluginHostMessage::Status(error.to_string())),
        }
    }
    record(
        messages,
        PluginHostMessage::Status(format!("Reloaded {succeeded} enabled plugin(s).")),
    );
}

fn activate(
    manifest: &Manifest,
    directory: &Path,
    running: Running<'_>,
    player_context: &PluginPlayerFileContext,
) -> Result<(), PluginHostError> {
    let Running {
        paths,
        messages,
        sessions,
        plugin_directories,
    } = running;
    let player_key = PluginInstanceKey::player(&manifest.identifier);
    if !paths.port.allows(&manifest.identifier) || sessions.contains_key(&player_key) {
        return Ok(());
    }
    if !crate::plugin_preferences::current_runtime_supports(manifest) {
        return Err(PluginHostError::UnavailableCapabilities(
            manifest.name.clone(),
        ));
    }
    let grants = load_grants(&paths.permissions_path, &manifest.identifier)?;
    let session = PluginRuntimeSession::start_package_entry_with_player_context(
        directory,
        manifest,
        &grants,
        player_context.clone(),
        paths.player_mpv.clone(),
        paths.ui.clone(),
    )
    .map_err(|source| PluginHostError::PlayerStart {
        name: manifest.name.clone(),
        source,
    })?;
    paths.ui.input.add(&session.input);
    sessions.insert(player_key, session);
    plugin_directories.insert(
        manifest.identifier.clone(),
        PluginDirectory {
            path: directory.to_path_buf(),
            name: manifest.name.clone(),
            subtitle_providers: manifest.subtitle_providers.clone(),
        },
    );
    if !manifest.subtitle_providers.is_empty() {
        record(
            messages,
            PluginHostMessage::SubtitleProviders(
                manifest.identifier.clone(),
                manifest.subtitle_providers.clone(),
            ),
        );
    }
    if let Some(label) = manifest.sidebar_tab_name.as_ref() {
        record(
            messages,
            PluginHostMessage::SidebarTabAdded {
                plugin_identifier: manifest.identifier.clone(),
                label: label.clone(),
            },
        );
    }
    record(
        messages,
        PluginHostMessage::Status(format!("{} is active.", manifest.name)),
    );
    Ok(())
}

fn player_plugin_session<'a>(
    sessions: &'a BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
    route: &PlayerPluginRoute,
) -> Option<&'a PluginRuntimeSession> {
    sessions
        .get(&PluginInstanceKey::player(&route.identifier))
        .filter(|session| session.realm == route.realm)
}
