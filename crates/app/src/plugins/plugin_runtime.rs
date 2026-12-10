//! Bounded JavaScript entry evaluation for permission-reviewed plugins.

mod console;
mod core_api;
pub(crate) mod developer;
mod error;
mod events;
mod execution;
#[cfg(test)]
mod execution_tests;
mod file_api;
pub(crate) mod input;
mod js_errors;
mod menu;
mod messaging;
mod modules;
mod mpv_api;
mod mpv_commands;
mod mpv_hooks;
mod mpv_properties;
mod network;
mod output;
mod permissions;
mod playlist_api;
mod preferences_api;
mod preferences_store;
pub(crate) mod standalone;
pub(crate) mod subtitles;
#[cfg(test)]
mod tests;
mod timers;
pub(crate) mod utilities;
mod web_socket;
mod webviews;
mod worker;

use crate::plugin_files::{PluginFiles, PluginPlayerFileContext};
pub(crate) use error::{PluginRuntimeError, RuntimeQueue};
use events::validate_player_event_name;
use execution::ExecutionControl;
use messaging::validate_plugin_message;
use modules::{PluginModuleContext, read_package_script};
use network::NetworkWorkerContext;
use permissions::{AvailablePermissions, reviewed_permissions};
pub(crate) use preferences_api::PluginPreferences;
use riina_core::{
    Command,
    plugin::{Manifest, OverlayEffect, WindowAction},
    plugin_menu::PluginMenuItem,
    plugin_sidebar::PluginSidebarEffect,
};
use std::{
    collections::BTreeSet,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use worker::run_entry_worker;

const MAX_ENTRY_BYTES: usize = 1024 * 1024;
static NEXT_REALM: AtomicU64 = AtomicU64::new(1);
const MAX_RUNTIME_MEMORY: usize = 32 * 1024 * 1024;
// QuickJS counts native host bindings as well as JS frames. Leave room for
// bounded menu trees and event dispatch while retaining a fixed stack limit.
const MAX_STACK_BYTES: usize = 512 * 1024;
const MAX_HOST_EVENTS: usize = 128;
const MAX_MESSAGE_CHARS: usize = 2048;
const MAX_OVERLAY_INTENT_BYTES: usize = 1024 * 1024;
const MAX_PLUGIN_MESSAGE_BYTES: usize = 1024 * 1024;
const MAX_HOST_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
#[derive(Debug, Clone, PartialEq)]
pub enum HostEvent {
    Ui(UiEffect),
    Console(console::Message),
    Overlay(OverlayEffect),
    Sidebar(PluginSidebarEffect),
    MenuUpdate(Vec<PluginMenuItem>),
    PluginMessage(crate::plugins::plugin_players::Message),
    CreatePluginPlayer(u64, crate::plugins::plugin_players::Options),
}

#[derive(Debug, Clone, PartialEq)]
pub enum UiEffect {
    Log(String),
    ShowOsd {
        message: String,
        media_generation: Option<u64>,
    },
    ShowAlert(String),
    CoreCommand(Command),
    SetUiVisibility(bool),
    WindowAction(WindowAction),
}

enum RuntimeCommand {
    EvaluateDeveloper(developer::Request),
    DeliverOverlayMessage(String, serde_json::Value),
    DeliverSidebarMessage(String, serde_json::Value),
    DeliverPluginMenuAction(String),
    BuildPlaylistMenu {
        request: u64,
        indices: Arc<[usize]>,
        deadline: Instant,
        response: SyncSender<Vec<PluginMenuItem>>,
    },
    ActivatePlaylistMenuItem(u64, String),
    DeliverPluginMessage(String, serde_json::Value, Option<String>),
    DeliverPlayerEvent(String, Option<Arc<serde_json::Value>>, Option<u64>),
    DeliverWindowModeEvent(&'static str, bool, crate::plugin_files::WindowModes),
    DeliverStandaloneMessage(u64, String, serde_json::Value),
    DeliverInput(input::Request),
    DeliverMpvHook(u32, riina_mpv::MpvHookContinuation),
    Barrier(mpsc::SyncSender<()>),
    DeliverNetworkResult(
        u32,
        Result<serde_json::Value, crate::plugin_http::PluginHttpError>,
    ),
    DeliverNetworkDownload(u32, Result<(), PluginRuntimeError>),
    DeliverXmlRpcResult(u32, crate::plugin_http::XmlrpcReply),
    DeliverWebSocket(web_socket::Delivery),
    RunSubtitleProvider(subtitles::Job),
    DeliverUtility(utilities::Delivery),
    Shutdown,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GlobalApiMode {
    Controller,
    Child,
}

struct PluginWorkerHost {
    developer: developer::Prepared,
    dialogs: utilities::PluginDialogs,
    input: Arc<input::Endpoint>,
    standalone: Arc<standalone::Endpoint>,
    execution: Arc<ExecutionControl>,
    global_api_mode: Option<GlobalApiMode>,
    player_label: Option<String>,
    module_context: Option<PluginModuleContext>,
    file_system: PluginFiles,
    player_mpv: Option<riina_mpv::CommandSender>,
    preferences: PluginPreferences,
    events: Arc<Mutex<Vec<HostEvent>>>,
    player_event_subscriptions: Arc<Mutex<BTreeSet<String>>>,
    observed_mpv_properties: Arc<Mutex<BTreeSet<String>>>,
    mpv_property_observation_requests: Arc<Mutex<BTreeSet<String>>>,
}

#[derive(Clone, Default)]
pub(crate) struct PluginUi {
    pub(crate) developer: developer::Directory,
    pub(crate) dialogs: utilities::PluginDialogs,
    pub(crate) input: input::Router,
    pub(crate) windows: standalone::Hub,
    pub(crate) player_label: Option<String>,
}

struct PluginStorageContext {
    ui: PluginUi,
    plugin_name: String,
    file_system: PluginFiles,
    player_mpv: Option<riina_mpv::CommandSender>,
    allowed_domains: Vec<String>,
    preferences: PluginPreferences,
}

impl PluginStorageContext {
    fn for_package(
        root: &Path,
        manifest: &Manifest,
        ui: PluginUi,
    ) -> Result<Self, PluginRuntimeError> {
        Ok(Self {
            ui,
            plugin_name: manifest.name.clone(),
            file_system: PluginFiles::for_package(root, &manifest.identifier),
            player_mpv: None,
            allowed_domains: manifest.allowed_domains.clone(),
            preferences: PluginPreferences::for_package(root, manifest)?,
        })
    }
}

/// Owns a persistent QuickJS realm on its worker so plugin callbacks never run
/// on the UI or playback thread.
pub struct PluginRuntimeSession {
    pub(crate) realm: u64,
    pub(crate) input: Arc<input::Endpoint>,
    execution: Arc<ExecutionControl>,
    commands: SyncSender<RuntimeCommand>,
    events: Arc<Mutex<Vec<HostEvent>>>,
    file_system: PluginFiles,
    player_event_subscriptions: Arc<Mutex<BTreeSet<String>>>,
    mpv_property_observation_requests: Arc<Mutex<BTreeSet<String>>>,
    worker: Option<JoinHandle<()>>,
}

impl PluginRuntimeSession {
    #[cfg(test)]
    pub fn start_package_entry(
        package_root: &Path,
        manifest: &Manifest,
        granted_permissions: &[String],
    ) -> Result<Self, PluginRuntimeError> {
        Self::start_package_entry_with_player_context(
            package_root,
            manifest,
            granted_permissions,
            PluginPlayerFileContext::default(),
            None,
            PluginUi::default(),
        )
    }

    pub(crate) fn start_package_entry_with_player_context(
        package_root: &Path,
        manifest: &Manifest,
        granted_permissions: &[String],
        player_context: PluginPlayerFileContext,
        player_mpv: Option<riina_mpv::CommandSender>,
        ui: PluginUi,
    ) -> Result<Self, PluginRuntimeError> {
        let (source, module_context) = read_package_script(package_root, &manifest.entry)?;
        let mut storage = PluginStorageContext::for_package(package_root, manifest, ui)?;
        storage.file_system.set_player_context(player_context);
        storage.player_mpv = player_mpv;
        Self::start_entry_with_context(
            &source,
            &manifest.identifier,
            &manifest.permissions,
            granted_permissions,
            manifest.global_entry.as_ref().map(|_| GlobalApiMode::Child),
            Some(module_context),
            storage,
        )
    }

    pub fn start_package_global_entry(
        package_root: &Path,
        manifest: &Manifest,
        granted_permissions: &[String],
        ui: PluginUi,
    ) -> Result<Self, PluginRuntimeError> {
        let Some(entry) = manifest.global_entry.as_deref() else {
            return Err(PluginRuntimeError::Rejected(
                "Plugin does not declare a global entry",
            ));
        };
        let (source, module_context) = read_package_script(package_root, entry)?;
        let storage = PluginStorageContext::for_package(package_root, manifest, ui)?;
        Self::start_entry_with_context(
            &source,
            &format!("{}.global", manifest.identifier),
            &manifest.permissions,
            granted_permissions,
            Some(GlobalApiMode::Controller),
            Some(module_context),
            storage,
        )
    }

    #[cfg(test)]
    pub fn start_entry(
        source: &str,
        plugin_identifier: &str,
        requested_permissions: &[String],
        granted_permissions: &[String],
    ) -> Result<Self, PluginRuntimeError> {
        Self::start_entry_with_context(
            source,
            plugin_identifier,
            requested_permissions,
            granted_permissions,
            None,
            None,
            PluginStorageContext {
                ui: PluginUi::default(),
                plugin_name: plugin_identifier.to_owned(),
                file_system: PluginFiles::temporary(plugin_identifier),
                player_mpv: None,
                allowed_domains: Vec::new(),
                preferences: PluginPreferences::temporary(),
            },
        )
    }

    fn start_entry_with_context(
        source: &str,
        plugin_identifier: &str,
        requested_permissions: &[String],
        granted_permissions: &[String],
        global_api_mode: Option<GlobalApiMode>,
        module_context: Option<PluginModuleContext>,
        storage: PluginStorageContext,
    ) -> Result<Self, PluginRuntimeError> {
        if source.len() > MAX_ENTRY_BYTES {
            return Err(PluginRuntimeError::Rejected(
                "Plugin entry exceeds the 1 MiB execution limit",
            ));
        }
        let permissions = reviewed_permissions(requested_permissions, granted_permissions)?;
        let execution = Arc::new(ExecutionControl::new());
        let worker_execution = execution.clone();
        let (commands, receiver) = mpsc::sync_channel(32);
        let input = Arc::new(input::Endpoint::new(
            commands.clone(),
            storage.ui.input.bindings.clone(),
        ));
        let developer = storage.ui.developer.prepare(
            &storage.plugin_name,
            global_api_mode == Some(GlobalApiMode::Controller),
            commands.clone(),
        );
        let standalone = storage.ui.windows.register(
            storage.plugin_name,
            module_context.as_ref().map(|module| module.root.clone()),
            execution.clone(),
            commands.clone(),
        );
        let worker_input = input.clone();
        let (ready_sender, ready_receiver) = mpsc::sync_channel(1);
        let events = Arc::new(Mutex::new(Vec::new()));
        let session_file_system = storage.file_system.clone();
        let worker_events = events.clone();
        let player_event_subscriptions = Arc::new(Mutex::new(BTreeSet::new()));
        let worker_player_event_subscriptions = player_event_subscriptions.clone();
        let observed_mpv_properties = Arc::new(Mutex::new(BTreeSet::new()));
        let worker_observed_mpv_properties = observed_mpv_properties.clone();
        let mpv_property_observation_requests = Arc::new(Mutex::new(BTreeSet::new()));
        let worker_mpv_property_observation_requests = mpv_property_observation_requests.clone();
        let network_active = Arc::new(AtomicUsize::new(0));
        let network_commands = commands.clone();
        let network_context = NetworkWorkerContext {
            commands: network_commands,
            allowed_domains: storage.allowed_domains,
            active: network_active,
        };
        let source = source.to_owned();
        let plugin_identifier = plugin_identifier.to_owned();
        let thread_name = format!(
            "plugin-{}",
            plugin_identifier.chars().take(32).collect::<String>()
        );
        let worker = crate::background::spawn_named(thread_name, move || {
            run_entry_worker(
                source,
                plugin_identifier,
                permissions,
                PluginWorkerHost {
                    developer,
                    dialogs: storage.ui.dialogs,
                    input: worker_input,
                    standalone,
                    execution: worker_execution,
                    global_api_mode,
                    player_label: storage.ui.player_label,
                    module_context,
                    file_system: storage.file_system,
                    player_mpv: storage.player_mpv,
                    preferences: storage.preferences,
                    events: worker_events,
                    player_event_subscriptions: worker_player_event_subscriptions,
                    observed_mpv_properties: worker_observed_mpv_properties,
                    mpv_property_observation_requests: worker_mpv_property_observation_requests,
                },
                receiver,
                ready_sender,
                network_context,
            );
        })
        .map_err(PluginRuntimeError::failed("Could not start plugin worker"))?;
        match execution::wait_for_startup(&execution, ready_receiver, Duration::from_secs(3)) {
            Ok(Ok(())) => Ok(Self {
                realm: NEXT_REALM.fetch_add(1, Ordering::Relaxed),
                input,
                execution,
                commands,
                events,
                file_system: session_file_system,
                player_event_subscriptions,
                mpv_property_observation_requests,
                worker: Some(worker),
            }),
            Ok(Err(error)) => {
                // The named worker records panics before returning.
                let _ = worker.join();
                Err(error)
            }
            Err(error) => {
                execution.cancel();
                // A full queue already wakes the worker to observe cancellation.
                let _ = commands.try_send(RuntimeCommand::Shutdown);
                // Keep the initialization error as the result of this attempt.
                let _ = worker.join();
                Err(PluginRuntimeError::failed(
                    "Plugin worker did not initialize",
                )(error))
            }
        }
    }

    pub(crate) fn update_player_file_context(&self, context: PluginPlayerFileContext) {
        self.file_system.set_player_context(context);
    }

    pub fn deliver_overlay_message(
        &self,
        name: String,
        data: serde_json::Value,
    ) -> Result<(), PluginRuntimeError> {
        // The session's worker owns the authoritative state. Host callers send
        // bounded data here; the worker validates subscription and lifecycle.
        if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
            return Err(PluginRuntimeError::Rejected(
                "Overlay message name is invalid or exceeds 256 bytes",
            ));
        }
        let data_bytes =
            serde_json::to_vec(&data).map_err(|error| PluginRuntimeError::InvalidJson {
                subject: "Overlay message",
                detail: error.to_string(),
            })?;
        if data_bytes.len() > MAX_OVERLAY_INTENT_BYTES {
            return Err(PluginRuntimeError::Rejected(
                "Overlay message exceeds the 1 MiB limit",
            ));
        }
        self.commands
            .try_send(RuntimeCommand::DeliverOverlayMessage(name, data))
            .map_err(PluginRuntimeError::queue(RuntimeQueue::Message))
    }

    pub fn deliver_sidebar_message(
        &self,
        name: String,
        data: serde_json::Value,
    ) -> Result<(), PluginRuntimeError> {
        validate_plugin_message(&name, &data)?;
        self.commands
            .try_send(RuntimeCommand::DeliverSidebarMessage(name, data))
            .map_err(PluginRuntimeError::queue(RuntimeQueue::Message))
    }

    pub(crate) fn deliver_plugin_menu_action(
        &self,
        item_id: String,
    ) -> Result<(), PluginRuntimeError> {
        if item_id.is_empty() || item_id.len() > 64 {
            return Err(PluginRuntimeError::Rejected(
                "Plugin menu action identifier is invalid",
            ));
        }
        self.commands
            .try_send(RuntimeCommand::DeliverPluginMenuAction(item_id))
            .map_err(PluginRuntimeError::queue(RuntimeQueue::Event))
    }

    pub(crate) fn build_playlist_menu(
        &self,
        request: u64,
        indices: Arc<[usize]>,
        deadline: Instant,
    ) -> Option<mpsc::Receiver<Vec<PluginMenuItem>>> {
        let (response, result) = mpsc::sync_channel(1);
        self.commands
            .try_send(RuntimeCommand::BuildPlaylistMenu {
                request,
                indices,
                deadline,
                response,
            })
            .ok()?;
        Some(result)
    }

    pub(crate) fn activate_playlist_menu_item(&self, request: u64, id: String) {
        // A full or closed runtime queue drops the activation.
        let _ = self
            .commands
            .try_send(RuntimeCommand::ActivatePlaylistMenuItem(request, id));
    }

    pub fn deliver_plugin_message(
        &self,
        name: String,
        data: serde_json::Value,
        player_label: Option<String>,
    ) -> Result<(), PluginRuntimeError> {
        validate_plugin_message(&name, &data)?;
        self.commands
            .try_send(RuntimeCommand::DeliverPluginMessage(
                name,
                data,
                player_label,
            ))
            .map_err(PluginRuntimeError::queue(RuntimeQueue::Message))
    }

    pub(crate) fn is_subscribed_to_player_event(&self, name: &str) -> bool {
        // Delivery requires a valid subscription even after a failed update.
        self.player_event_subscriptions
            .lock()
            .is_ok_and(|subscriptions| subscriptions.contains(name))
    }

    pub(crate) fn take_mpv_property_observation_requests(&self) -> Vec<String> {
        self.mpv_property_observation_requests
            .lock()
            .map(|mut requests| std::mem::take(&mut *requests).into_iter().collect())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn deliver_player_event(
        &self,
        name: String,
        data: serde_json::Value,
    ) -> Result<(), PluginRuntimeError> {
        self.deliver_event(&name, Some(data.into()))
    }

    pub(crate) fn deliver_event(
        &self,
        name: &str,
        data: Option<Arc<serde_json::Value>>,
    ) -> Result<(), PluginRuntimeError> {
        self.deliver_event_at(name, data, self.file_system.media_generation())
    }

    pub(crate) fn deliver_event_at(
        &self,
        name: &str,
        data: Option<Arc<serde_json::Value>>,
        media_generation: Option<u64>,
    ) -> Result<(), PluginRuntimeError> {
        validate_player_event_name(name)?;
        if !self.is_subscribed_to_player_event(name) {
            return Ok(());
        }
        if let Some(value) = &data {
            let bytes = serde_json::to_vec(value.as_ref()).map_err(|error| {
                PluginRuntimeError::InvalidJson {
                    subject: "Plugin event data",
                    detail: error.to_string(),
                }
            })?;
            if bytes.len() > MAX_PLUGIN_MESSAGE_BYTES {
                return Err(PluginRuntimeError::Rejected(
                    "Plugin event data exceeds the 1 MiB limit",
                ));
            }
        }
        self.commands
            .try_send(RuntimeCommand::DeliverPlayerEvent(
                name.into(),
                data,
                media_generation,
            ))
            .map_err(PluginRuntimeError::queue(RuntimeQueue::Event))
    }

    pub(crate) fn deliver_window_mode_event(
        &self,
        event: &'static str,
        active: bool,
        modes: crate::plugin_files::WindowModes,
    ) -> Result<(), PluginRuntimeError> {
        self.commands
            .try_send(RuntimeCommand::DeliverWindowModeEvent(event, active, modes))
            .map_err(PluginRuntimeError::queue(RuntimeQueue::Event))
    }

    pub(crate) fn flush_events(&self, timeout: Duration) -> Result<(), PluginRuntimeError> {
        let (response, result) = mpsc::sync_channel(1);
        self.commands
            .try_send(RuntimeCommand::Barrier(response))
            .map_err(PluginRuntimeError::queue(RuntimeQueue::Event))?;
        result
            .recv_timeout(timeout)
            .map_err(PluginRuntimeError::failed(
                "Plugin event callbacks did not finish",
            ))
    }

    pub fn drain_events(&self) -> Result<Vec<HostEvent>, PluginRuntimeError> {
        let mut events = self
            .events
            .lock()
            .map_err(|_| PluginRuntimeError::Poisoned("Plugin event queue was poisoned"))?;
        Ok(std::mem::take(&mut *events))
    }
}

impl Drop for PluginRuntimeSession {
    fn drop(&mut self) {
        self.execution.cancel();
        // Wake an idle receiver. A full queue already guarantees a wakeup; the
        // cancellation flag prevents queued callbacks from delaying teardown.
        let _ = self.commands.try_send(RuntimeCommand::Shutdown);
        if let Some(worker) = self.worker.take() {
            // The named worker records panics before returning.
            let _ = worker.join();
        }
    }
}

/// Resolve and execute the already-validated entry again at activation time.
/// Rechecking containment prevents a replaced package file from escaping its root.
#[cfg(test)]
pub fn execute_package_entry(
    package_root: &Path,
    manifest: &Manifest,
    granted_permissions: &[String],
) -> Result<Vec<HostEvent>, PluginRuntimeError> {
    let session =
        PluginRuntimeSession::start_package_entry(package_root, manifest, granted_permissions)?;
    session.drain_events()
}

/// Evaluate an entry with only its granted host calls and collect startup events.
/// Keep a `PluginRuntimeSession` when the plugin needs to receive later messages.
#[cfg(test)]
pub fn execute_entry(
    source: &str,
    plugin_identifier: &str,
    requested_permissions: &[String],
    granted_permissions: &[String],
) -> Result<Vec<HostEvent>, PluginRuntimeError> {
    let session = PluginRuntimeSession::start_entry(
        source,
        plugin_identifier,
        requested_permissions,
        granted_permissions,
    )?;
    session.drain_events()
}
