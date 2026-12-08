//! Delivers window and playback events to the player realms and publishes their replies.

use super::{PluginDirectory, PluginHostPaths, PluginInstanceKey};
use crate::plugin_host::{
    PlayerPluginRoute, PluginHostMessage, WindowModeChange, host_message, record,
};
use crate::{
    plugin_files::{PlayerEvent, PluginPlayerFileContext},
    plugin_runtime::{HostEvent, PluginRuntimeSession},
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

pub(super) fn update_player_sessions(
    player_context: &PluginPlayerFileContext,
    events: &[PlayerEvent],
    messages: &Mutex<Vec<PluginHostMessage>>,
    sessions: &BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
) {
    for session in sessions.values() {
        session.update_player_file_context(player_context.clone());
        for event in events {
            if let Err(error) = session.deliver_event_at(
                &event.name,
                event.value.clone(),
                Some(event.media_generation),
            ) {
                record(messages, PluginHostMessage::Status(error.to_string()));
            }
        }
    }
}

pub(super) fn deliver_window_modes(
    changes: Vec<WindowModeChange>,
    player_context: &mut PluginPlayerFileContext,
    messages: &Mutex<Vec<PluginHostMessage>>,
    sessions: &BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
) {
    for (mode, active) in changes {
        let Some((event, modes)) = player_context.confirm_window_mode(mode, active) else {
            continue;
        };
        for session in sessions.values() {
            session.update_player_file_context(player_context.clone());
            if session.is_subscribed_to_player_event(event)
                && let Err(error) = session.deliver_window_mode_event(event, active, modes)
            {
                record(messages, PluginHostMessage::Status(error.to_string()));
            }
        }
    }
}

pub(super) fn broadcast_player_event(
    name: &str,
    messages: &Mutex<Vec<PluginHostMessage>>,
    sessions: &BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
) {
    for session in sessions.values() {
        if let Err(error) = session.deliver_event(name, None) {
            record(messages, PluginHostMessage::Status(error.to_string()));
        }
    }
}

pub(super) fn flush_closing_sessions(
    messages: &Mutex<Vec<PluginHostMessage>>,
    sessions: &BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
) {
    let mut notified_sessions = Vec::new();
    for session in sessions.values() {
        if session.is_subscribed_to_player_event("iina.window-will-close") {
            match session.deliver_event("iina.window-will-close", None) {
                Ok(()) => notified_sessions.push(session),
                Err(error) => record(messages, PluginHostMessage::Status(error.to_string())),
            }
        }
    }
    for session in notified_sessions {
        if let Err(error) = session.flush_events(Duration::from_secs(2)) {
            record(messages, PluginHostMessage::Status(error.to_string()));
        }
    }
}

pub(super) fn deliver_window_loaded(
    identifier: &str,
    messages: &Arc<Mutex<Vec<PluginHostMessage>>>,
    sessions: &BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
) {
    let key = PluginInstanceKey::player(identifier);
    if let Some(session) = sessions.get(&key)
        && let Err(error) = session.deliver_event("iina.window-loaded", None)
    {
        record(messages, PluginHostMessage::Status(error.to_string()));
    }
}

pub(super) fn deliver_activation_events(
    identifier: &str,
    window_loaded: bool,
    player_context: &PluginPlayerFileContext,
    messages: &Arc<Mutex<Vec<PluginHostMessage>>>,
    sessions: &BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
) {
    if window_loaded {
        deliver_window_loaded(identifier, messages, sessions);
    }
    if player_context.mpv_initialized()
        && let Some(session) = sessions.get(&PluginInstanceKey::player(identifier))
        && let Err(error) = session.deliver_event("iina.mpv-initialized", None)
    {
        record(messages, PluginHostMessage::Status(error.to_string()));
    }
}

pub(super) fn pump_session_events(
    paths: &PluginHostPaths,
    messages: &Arc<Mutex<Vec<PluginHostMessage>>>,
    sessions: &BTreeMap<PluginInstanceKey, PluginRuntimeSession>,
    plugin_directories: &BTreeMap<String, PluginDirectory>,
) {
    for (key, session) in sessions {
        let directory = plugin_directories.get(&key.identifier);
        let display_name = directory.map_or(key.identifier.as_str(), |plugin| plugin.name.as_str());
        for property in session.take_mpv_property_observation_requests() {
            record(messages, PluginHostMessage::ObserveMpvProperty(property));
        }
        let events = match session.drain_events() {
            Ok(events) => events,
            Err(error) => {
                record(messages, PluginHostMessage::Status(error.to_string()));
                continue;
            }
        };
        for event in events {
            match event {
                HostEvent::PluginMessage(message) => {
                    if let Err(error) =
                        paths
                            .global
                            .deliver(&paths.port, key.identifier.clone(), message)
                    {
                        record(messages, PluginHostMessage::Status(error.to_string()));
                    }
                }
                HostEvent::CreatePluginPlayer(_, _) => {}
                HostEvent::Overlay(effect) => {
                    if let Some(plugin_directory) = directory {
                        record(
                            messages,
                            PluginHostMessage::Overlay {
                                route: PlayerPluginRoute {
                                    identifier: key.identifier.clone(),
                                    realm: session.realm,
                                },
                                plugin_directory: plugin_directory.path.clone(),
                                effect,
                            },
                        );
                    }
                }
                HostEvent::Sidebar(effect) => {
                    if let Some(plugin_directory) = directory {
                        record(
                            messages,
                            PluginHostMessage::Sidebar {
                                route: PlayerPluginRoute {
                                    identifier: key.identifier.clone(),
                                    realm: session.realm,
                                },
                                plugin_directory: plugin_directory.path.clone(),
                                effect,
                            },
                        );
                    }
                }
                HostEvent::MenuUpdate(items) => {
                    record(
                        messages,
                        PluginHostMessage::PluginMenuUpdated {
                            plugin_identifier: key.identifier.clone(),
                            plugin_name: display_name.to_owned(),
                            global: false,
                            items,
                        },
                    );
                }
                HostEvent::Ui(effect) => {
                    record(
                        messages,
                        host_message(&key.identifier, display_name, effect),
                    );
                }
                HostEvent::Console(message) => {
                    let component = format!("plugin/{}", key.identifier);
                    crate::diagnostics::log(message.level, &component, &message.text);
                }
            }
        }
    }
}
