//! Bind the source-matched Network pane to validated persisted settings.
use slint::ComponentHandle;

use super::model::{PreferenceSection, SectionError};
use crate::PreferencesWindow;
use riina_core::Preferences;
use riina_core::network_preferences::{Connection, LiveConnection, RtspTransport};

pub(crate) struct ConnectionEdit {
    user_agent: Option<String>,
    http_proxy: Option<String>,
    rtsp_transport: Option<RtspTransport>,
}

impl ConnectionEdit {
    pub(crate) fn between(previous: &Connection, current: &Connection) -> Option<Self> {
        (previous != current).then(|| Self {
            user_agent: (previous.user_agent != current.user_agent)
                .then(|| current.user_agent.clone()),
            http_proxy: (previous.http_proxy != current.http_proxy)
                .then(|| current.http_proxy.clone()),
            rtsp_transport: (previous.rtsp_transport != current.rtsp_transport)
                .then_some(current.rtsp_transport),
        })
    }

    pub(crate) fn adopt(&self, saved: &mut Connection) {
        if let Some(agent) = &self.user_agent {
            saved.user_agent.clone_from(agent);
        }
        if let Some(proxy) = &self.http_proxy {
            saved.http_proxy.clone_from(proxy);
        }
        if let Some(transport) = self.rtsp_transport {
            saved.rtsp_transport = transport;
        }
    }

    pub(crate) fn update_form(&self, window: &PreferencesWindow) {
        let form = window.global::<crate::NetworkSettingsState>();
        if let Some(agent) = &self.user_agent {
            form.set_network_user_agent(agent.as_str().into());
        }
        if let Some(proxy) = &self.http_proxy {
            form.set_network_http_proxy(proxy.as_str().into());
        }
        if let Some(transport) = self.rtsp_transport {
            form.set_network_rtsp_transport_index(transport_index(transport));
        }
    }

    pub(crate) fn live(&self) -> LiveConnection {
        LiveConnection {
            user_agent: self.user_agent.clone().filter(|value| !value.is_empty()),
            rtsp_transport: self.rtsp_transport,
        }
    }
}

impl PreferenceSection for Connection {
    fn get(all: &Preferences) -> Self {
        all.network.clone()
    }

    fn put(self, all: &mut Preferences) {
        all.network = self;
    }

    fn read_window(window: &PreferencesWindow) -> Result<Self, SectionError> {
        current_window(window).map_err(SectionError::from)
    }

    fn write_window(&self, window: &PreferencesWindow) {
        install_window(window, self);
    }
}

pub(crate) fn transport_index(transport: RtspTransport) -> i32 {
    match transport {
        RtspTransport::Lavf => 0,
        RtspTransport::Tcp => 1,
        RtspTransport::Udp => 2,
        RtspTransport::Http => 3,
    }
}

pub(crate) fn transport(index: i32) -> Option<RtspTransport> {
    RtspTransport::ALL
        .get(usize::try_from(index).ok()?)
        .copied()
}

pub(crate) fn current_window(window: &crate::PreferencesWindow) -> Result<Connection, String> {
    let form = window.global::<crate::NetworkSettingsState>();
    let preferences = Connection {
        user_agent: form.get_network_user_agent().to_string(),
        http_proxy: form.get_network_http_proxy().to_string(),
        rtsp_transport: transport(form.get_network_rtsp_transport_index())
            .ok_or_else(|| "Invalid RTSP transport selection".to_owned())?,
    };
    preferences.validate().map_err(|error| error.to_string())?;
    Ok(preferences)
}

pub(crate) fn install_window(window: &crate::PreferencesWindow, preferences: &Connection) {
    let form = window.global::<crate::NetworkSettingsState>();
    form.set_network_user_agent(preferences.user_agent.clone().into());
    form.set_network_http_proxy(preferences.http_proxy.clone().into());
    form.set_network_rtsp_transport_index(transport_index(preferences.rtsp_transport));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtsp_transport_selection_preserves_source_order_and_tcp_default() {
        assert_eq!(transport_index(RtspTransport::Tcp), 1);
        assert_eq!(transport(0), Some(RtspTransport::Lavf));
        assert_eq!(transport(1), Some(RtspTransport::Tcp));
        assert_eq!(transport(2), Some(RtspTransport::Udp));
        assert_eq!(transport(3), Some(RtspTransport::Http));
        assert_eq!(transport(4), None);
    }
}
