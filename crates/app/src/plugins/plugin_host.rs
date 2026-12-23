//! Player-lifetime host for playback plugins and their application entry routes.

mod application;
mod catalog;
mod error;
mod player;
mod playlist_menu;
mod ui_activity;

use crate::{
    plugin_files::{PluginPlayerFileContext, WindowProperties},
    plugin_runtime::{PluginUi, UiEffect},
    plugin_snapshot::{playback_history_values, recent_document_values, version_snapshot},
    plugins::plugin_players::Ticket,
};
#[cfg(any(target_os = "macos", test))]
pub(crate) use application::GlobalMenu;
pub(crate) use application::{GlobalHandle, GlobalHost};
use application::{PackageChange, PlayerPort};
use catalog::enabled_packages;
pub(crate) use error::PluginHostError;
use player::{PluginHostPaths, run_host};
pub(crate) use playlist_menu::PlaylistMenuContribution;
use riina_core::{
    Command,
    plugin::{OverlayEffect, WindowAction},
    plugin_menu::PluginMenuItem,
    plugin_sidebar::PluginSidebarEffect,
};
use riina_ui::PlayerWindowMode;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::Ordering, mpsc},
    thread::JoinHandle,
    time::Duration,
};
use ui_activity::UiActivity;

pub(crate) type WindowModeChange = (PlayerWindowMode, bool);

const MAX_PENDING_MESSAGES: usize = 256;
const HOST_COMMAND_CAPACITY: usize = 64;
// Timers and cross-context callbacks produce events while no host command arrives.
const HOST_EVENT_POLL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlayerPluginRoute {
    pub(crate) identifier: String,
    pub(crate) realm: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PluginHostMessage {
    Log(String),
    ShowOsd {
        message: String,
        plugin_name: String,
        media_generation: Option<u64>,
    },
    ShowAlert(String, String),
    Status(String),
    PlayerCommand(Command),
    SetUiVisibility(bool),
    WindowAction(WindowAction),
    ObserveMpvProperty(String),
    Overlay {
        route: PlayerPluginRoute,
        plugin_directory: PathBuf,
        effect: OverlayEffect,
    },
    RemoveOverlay(String),
    Sidebar {
        route: PlayerPluginRoute,
        plugin_directory: PathBuf,
        effect: PluginSidebarEffect,
    },
    RemoveSidebar(String),
    SidebarTabAdded {
        plugin_identifier: String,
        label: String,
    },
    PluginMenuUpdated {
        plugin_identifier: String,
        plugin_name: String,
        global: bool,
        items: Vec<PluginMenuItem>,
    },
    RemovePluginMenu(String),
    SubtitleProviders(String, Vec<riina_core::plugin::SubtitleProvider>),
}

#[derive(Clone)]
pub(crate) struct PluginHostHandle {
    pub(crate) ui: PluginUi,
    pub(crate) global: GlobalHandle,
    commands: mpsc::SyncSender<PluginCommand>,
    messages: Arc<Mutex<Vec<PluginHostMessage>>>,
    ui_activity: Arc<UiActivity>,
}

impl PluginHostHandle {
    pub(crate) fn run_subtitle_provider(
        &self,
        key: String,
        job: crate::plugin_runtime::subtitles::Job,
    ) {
        let command = PluginCommand::RunSubtitleProvider(key, job);
        if let Err(mpsc::TrySendError::Full(command) | mpsc::TrySendError::Disconnected(command)) =
            self.commands.try_send(command)
            && let PluginCommand::RunSubtitleProvider(_, job) = command
        {
            job.fail(crate::plugin_runtime::PluginRuntimeError::Rejected(
                "The subtitle plugin host is unavailable or busy",
            ));
        }
    }

    pub(crate) fn after_initial_plugins(&self, ready: impl FnOnce() + Send + 'static) {
        // The host defers queued work until all startup entry points have run.
        let command = PluginCommand::AfterInitialPlugins(Box::new(ready));
        if let Err(mpsc::TrySendError::Full(command) | mpsc::TrySendError::Disconnected(command)) =
            self.commands.try_send(command)
            && let PluginCommand::AfterInitialPlugins(ready) = command
        {
            ready();
        }
    }

    pub(crate) fn update_player_file_context(
        &self,
        context: PluginPlayerFileContext,
    ) -> Result<(), PluginHostError> {
        self.commands
            .try_send(PluginCommand::UpdatePlayerFileContext(context))
            .map_err(PluginHostError::command)
    }

    pub(crate) fn update_window_properties(
        &self,
        properties: impl Into<WindowProperties>,
    ) -> Result<(), PluginHostError> {
        self.commands
            .try_send(PluginCommand::UpdateWindowProperties(properties.into()))
            .map_err(PluginHostError::command)
    }

    pub(crate) fn flush_window_modes(&self, pending: &mut Vec<WindowModeChange>) {
        if !pending.is_empty()
            && let Err(mpsc::TrySendError::Full(PluginCommand::WindowModes(changes))) = self
                .commands
                .try_send(PluginCommand::WindowModes(std::mem::take(pending)))
        {
            *pending = changes;
        }
    }

    pub(crate) fn notify_window_loaded(&self) -> Result<(), PluginHostError> {
        self.commands
            .try_send(PluginCommand::WindowLoaded)
            .map_err(PluginHostError::command)
    }

    #[cfg(test)]
    fn notify_plugin_overlay_loaded(&self) -> Result<(), PluginHostError> {
        self.commands
            .try_send(PluginCommand::PluginOverlayLoaded(None))
            .map_err(PluginHostError::command)
    }

    pub(crate) fn notify_plugin_page_loaded(
        &self,
        route: PlayerPluginRoute,
    ) -> Result<(), PluginHostError> {
        self.commands
            .try_send(PluginCommand::PluginOverlayLoaded(Some(route)))
            .map_err(PluginHostError::command)
    }

    pub(crate) fn notify_thumbnails_ready(&self) -> Result<(), PluginHostError> {
        self.commands
            .try_send(PluginCommand::ThumbnailsReady)
            .map_err(PluginHostError::command)
    }

    pub(crate) fn notify_menu_update(&self) -> Result<(), PluginHostError> {
        self.commands
            .try_send(PluginCommand::MenuUpdate)
            .map_err(PluginHostError::command)
    }

    pub(crate) fn reload_all(&self) -> Result<(), PluginHostError> {
        self.global.change(PackageChange::Reload(BTreeSet::new()))
    }

    pub(crate) fn notify_window_will_close(
        &self,
        pending: Vec<WindowModeChange>,
    ) -> Result<(), PluginHostError> {
        let (response, result) = mpsc::sync_channel(1);
        self.commands
            .try_send(PluginCommand::WindowWillClose(pending, response))
            .map_err(PluginHostError::command)?;
        result
            .recv_timeout(Duration::from_secs(2))
            .map_err(PluginHostError::failed(
                "Plugin host did not prepare window shutdown",
            ))
    }

    pub(crate) fn deliver_overlay_message(
        &self,
        route: PlayerPluginRoute,
        name: String,
        data: serde_json::Value,
    ) -> Result<(), PluginHostError> {
        self.commands
            .try_send(PluginCommand::DeliverOverlayMessage { route, name, data })
            .map_err(PluginHostError::command)
    }

    pub(crate) fn deliver_sidebar_message(
        &self,
        route: PlayerPluginRoute,
        name: String,
        data: serde_json::Value,
    ) -> Result<(), PluginHostError> {
        self.commands
            .try_send(PluginCommand::DeliverSidebarMessage { route, name, data })
            .map_err(PluginHostError::command)
    }

    pub(crate) fn activate_plugin_menu_item(
        &self,
        identifier: String,
        global: bool,
        item_id: String,
    ) -> Result<(), PluginHostError> {
        if global {
            return self.global.activate_menu(identifier, item_id);
        }
        self.commands
            .try_send(PluginCommand::ActivatePluginMenuItem {
                identifier,
                item_id,
            })
            .map_err(PluginHostError::command)
    }

    pub(crate) fn drain_messages(&self) -> Result<Vec<PluginHostMessage>, PluginHostError> {
        let mut messages = self
            .messages
            .lock()
            .map_err(|_| PluginHostError::Rejected("Plugin host message queue was poisoned"))?;
        Ok(std::mem::take(&mut *messages))
    }

    pub(crate) fn has_active_sessions(&self) -> bool {
        self.ui_activity.has_active_sessions()
    }

    pub(crate) fn set_ui_waker(&self, wake: impl Fn() + Send + Sync + 'static) {
        self.ui_activity.set_waker(wake);
    }
}

pub(crate) struct PluginHost {
    handle: PluginHostHandle,
    port: Arc<PlayerPort>,
    player_start: Option<mpsc::SyncSender<Option<riina_mpv::CommandSender>>>,
    worker: Option<JoinHandle<()>>,
    #[cfg(test)]
    isolated_global: Option<GlobalHost>,
}

pub(crate) fn is_enabled_plugin(preferences_path: &Path, identifier: &str) -> bool {
    enabled_packages(
        &preferences_path.with_file_name("Plugins"),
        &preferences_path.with_file_name("plugin-enabled.json"),
    )
    .iter()
    .any(|plugin| plugin.manifest.identifier == identifier)
}

impl PluginHost {
    #[cfg(test)]
    pub(crate) fn start(
        preferences_path: &Path,
        recent_media: &[riina_core::RecentMedia],
        playback_history: &[riina_core::playback_history::Entry],
    ) -> Result<Self, PluginHostError> {
        let mut host = Self::prepare(preferences_path, recent_media, playback_history)?;
        host.start_player(None);
        Ok(host)
    }

    #[cfg(test)]
    pub(crate) fn prepare(
        preferences_path: &Path,
        recent_media: &[riina_core::RecentMedia],
        playback_history: &[riina_core::playback_history::Entry],
    ) -> Result<Self, PluginHostError> {
        let global = GlobalHost::start(preferences_path)?;
        let mut player = Self::prepare_for_application(
            preferences_path,
            recent_media,
            playback_history,
            global.handle(),
            None,
        )?;
        player.isolated_global = Some(global);
        Ok(player)
    }

    pub(crate) fn prepare_for_application(
        preferences_path: &Path,
        recent_media: &[riina_core::RecentMedia],
        playback_history: &[riina_core::playback_history::Entry],
        global: GlobalHandle,
        managed: Option<Arc<Ticket>>,
    ) -> Result<Self, PluginHostError> {
        let plugins_directory = preferences_path.with_file_name("Plugins");
        let permissions_path = preferences_path.with_file_name("plugin-permissions.json");
        let enabled_path = preferences_path.with_file_name("plugin-enabled.json");
        let (commands, receiver) = mpsc::sync_channel(HOST_COMMAND_CAPACITY);
        let (player_start, player_ready) = mpsc::sync_channel(1);
        let messages = Arc::new(Mutex::new(Vec::new()));
        let ui_activity = Arc::new(UiActivity::new());
        let label = managed.as_ref().map_or_else(
            || global.next_player_label(),
            |ticket| ticket.internal_label(),
        );
        let ui = PluginUi {
            player_label: managed
                .as_ref()
                .and_then(|ticket| ticket.options.label.clone()),
            ..PluginUi::default()
        };
        let port = Arc::new(PlayerPort {
            commands: commands.clone(),
            messages: messages.clone(),
            activity: ui_activity.clone(),
            closed: Default::default(),
            managed,
            label,
        });
        let worker_port = port.clone();
        let worker_global = global.clone();
        let worker_ui = ui.clone();
        let initial_player_context = PluginPlayerFileContext::default()
            .with_core_version(version_snapshot(None))
            .with_recent_documents(recent_document_values(recent_media).into())
            .with_playback_history(playback_history_values(playback_history).into());
        let worker = crate::background::spawn_named("riina-plugin-host", move || {
            let Ok(player_mpv) = player_ready.recv() else {
                return;
            };
            run_host(
                PluginHostPaths {
                    ui: worker_ui,
                    plugins_directory,
                    permissions_path,
                    enabled_path,
                    player_mpv,
                    global: worker_global,
                    port: worker_port,
                },
                initial_player_context,
                receiver,
            );
        })
        .map_err(PluginHostError::failed("Could not start plugin host"))?;
        let host = Self {
            handle: PluginHostHandle {
                ui,
                global,
                commands,
                messages,
                ui_activity,
            },
            player_start: Some(player_start),
            worker: Some(worker),
            port,
            #[cfg(test)]
            isolated_global: None,
        };
        // Register before returning the handle so even changes requested during
        // player startup reach this window in the normal command order.
        host.handle.global.join(&host.port)?;
        Ok(host)
    }

    pub(crate) fn handle(&self) -> PluginHostHandle {
        self.handle.clone()
    }

    pub(crate) fn attach_player(&mut self, commands: riina_mpv::CommandSender) {
        self.start_player(Some(commands));
    }

    fn start_player(&mut self, commands: Option<riina_mpv::CommandSender>) {
        if let Some(ready) = self.player_start.take() {
            // The requester may have stopped waiting; the reply then has no recipient.
            let _ = ready.send(commands);
        }
    }
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        // Bootstrap can be waiting on a UI dialog before reading the command queue.
        self.handle.ui.dialogs.stop();
        self.port.closed.store(true, Ordering::Release);
        if let Some(ticket) = &self.port.managed {
            ticket.close();
        }
        // An engine startup failure closes the gate before joining the host.
        drop(self.player_start.take());
        // A disconnected receiver means the host has already stopped.
        let _ = self.handle.commands.send(PluginCommand::Shutdown);
        if let Some(worker) = self.worker.take() {
            // The named worker records panics before returning.
            let _ = worker.join();
        }
    }
}

enum PluginCommand {
    AfterInitialPlugins(Box<dyn FnOnce() + Send>),
    Change(
        Arc<PackageChange>,
        Option<mpsc::SyncSender<Result<(), PluginHostError>>>,
    ),
    FromGlobal(String, String, serde_json::Value),
    GlobalMenu(PluginHostMessage),
    UpdatePlayerFileContext(PluginPlayerFileContext),
    UpdateWindowProperties(WindowProperties),
    WindowModes(Vec<WindowModeChange>),
    WindowLoaded,
    PluginOverlayLoaded(Option<PlayerPluginRoute>),
    ThumbnailsReady,
    MenuUpdate,
    WindowWillClose(Vec<WindowModeChange>, mpsc::SyncSender<()>),
    DeliverOverlayMessage {
        route: PlayerPluginRoute,
        name: String,
        data: serde_json::Value,
    },
    DeliverSidebarMessage {
        route: PlayerPluginRoute,
        name: String,
        data: serde_json::Value,
    },
    ActivatePluginMenuItem {
        identifier: String,
        item_id: String,
    },
    BuildPlaylistMenu(playlist_menu::BuildRequest),
    RunSubtitleProvider(String, crate::plugin_runtime::subtitles::Job),
    ActivatePlaylistMenuItem {
        request: u64,
        identifier: String,
        item_id: String,
    },
    Shutdown,
}

fn host_message(identifier: &str, display_name: &str, effect: UiEffect) -> PluginHostMessage {
    match effect {
        UiEffect::Log(message) => PluginHostMessage::Log(format!("{identifier}: {message}")),
        UiEffect::ShowOsd {
            message,
            media_generation,
        } => PluginHostMessage::ShowOsd {
            message,
            plugin_name: display_name.to_owned(),
            media_generation,
        },
        UiEffect::ShowAlert(message) => {
            PluginHostMessage::ShowAlert(identifier.to_owned(), message)
        }
        UiEffect::CoreCommand(command) => PluginHostMessage::PlayerCommand(command),
        UiEffect::SetUiVisibility(visible) => PluginHostMessage::SetUiVisibility(visible),
        UiEffect::WindowAction(action) => PluginHostMessage::WindowAction(action),
    }
}

fn record(messages: &Mutex<Vec<PluginHostMessage>>, message: PluginHostMessage) {
    let mut messages = riina_core::sync::lock(messages);
    if messages.len() < MAX_PENDING_MESSAGES {
        messages.push(message);
    }
}

#[cfg(test)]
mod tests;
