//! Typed network-cache settings shared by the UI, persistence, and player.
use crate::PreferenceError;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Optional mpv URL extraction preferences, matching IINA's ytdl settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OnlineVideos {
    pub enabled: bool,
    pub search_path: String,
    pub raw_options: String,
}

impl Default for OnlineVideos {
    fn default() -> Self {
        Self {
            enabled: true,
            search_path: String::new(),
            raw_options: String::new(),
        }
    }
}

impl OnlineVideos {
    pub fn validate(&self) -> Result<(), PreferenceError> {
        if self.search_path.contains('\0') || self.raw_options.contains('\0') {
            return Err(PreferenceError::new(
                "network_online_videos",
                "Online video options cannot contain a NUL character",
            ));
        }
        Ok(())
    }

    pub fn engine_options(&self) -> Result<Vec<(String, String)>, PreferenceError> {
        self.validate()?;
        Ok(vec![
            (
                "ytdl".into(),
                if self.enabled { "yes" } else { "no" }.into(),
            ),
            ("ytdl-raw-options".into(), self.raw_options.clone()),
        ])
    }

    /// Put the configured extractor folder and app folder before inherited PATH.
    pub fn process_search_path(
        &self,
        executable: &Path,
        inherited: Option<&std::ffi::OsStr>,
    ) -> Result<std::ffi::OsString, PreferenceError> {
        self.validate()?;
        let mut paths: Vec<PathBuf> = Vec::new();
        if !self.search_path.is_empty() {
            paths.push(PathBuf::from(&self.search_path));
        }
        if let Some(folder) = executable.parent() {
            paths.push(folder.to_owned());
        }
        if let Some(inherited) = inherited {
            paths.extend(std::env::split_paths(inherited));
        }
        std::env::join_paths(paths).map_err(|_| {
            PreferenceError::new("network_online_videos", "Invalid online video search path")
        })
    }
}

/// Connection options in IINA's Network section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Connection {
    pub user_agent: String,
    pub http_proxy: String,
    pub rtsp_transport: RtspTransport,
}

#[cfg(test)]
mod online_video_tests {
    use super::OnlineVideos;
    use std::path::PathBuf;

    #[test]
    fn online_video_options_follow_reference_defaults_and_custom_values() {
        let defaults = OnlineVideos::default();
        assert_eq!(
            defaults.engine_options().unwrap(),
            [
                ("ytdl".into(), "yes".into()),
                ("ytdl-raw-options".into(), "".into())
            ]
        );
        let configured = OnlineVideos {
            enabled: false,
            search_path: "C:\\tools".into(),
            raw_options: "proxy=http://proxy.example:8080".into(),
        };
        assert_eq!(
            configured.engine_options().unwrap(),
            [
                ("ytdl".into(), "no".into()),
                (
                    "ytdl-raw-options".into(),
                    "proxy=http://proxy.example:8080".into()
                ),
            ]
        );
        assert!(
            OnlineVideos {
                raw_options: "bad\0option".into(),
                ..defaults
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn custom_extractor_and_application_folders_precede_inherited_path() {
        let custom = std::env::temp_dir().join("riina-ytdl");
        let app = std::env::temp_dir().join("riina-app").join("riina.exe");
        let inherited = std::env::join_paths(["system-one", "system-two"]).unwrap();
        let preferences = OnlineVideos {
            search_path: custom.to_string_lossy().into_owned(),
            ..OnlineVideos::default()
        };
        let actual = preferences
            .process_search_path(&app, Some(&inherited))
            .unwrap();
        let paths: Vec<_> = std::env::split_paths(&actual).collect();
        assert_eq!(
            paths,
            [
                custom,
                app.parent().unwrap().to_owned(),
                PathBuf::from("system-one"),
                PathBuf::from("system-two")
            ]
        );
        assert!(
            OnlineVideos {
                search_path: "bad\0path".into(),
                ..OnlineVideos::default()
            }
            .process_search_path(&app, None)
            .is_err()
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RtspTransport {
    Lavf,
    Tcp,
    Udp,
    Http,
}

impl RtspTransport {
    pub const ALL: [Self; 4] = [Self::Lavf, Self::Tcp, Self::Udp, Self::Http];

    pub const fn native_value(self) -> &'static str {
        match self {
            Self::Lavf => "lavf",
            Self::Tcp => "tcp",
            Self::Udp => "udp",
            Self::Http => "http",
        }
    }
}

impl Default for Connection {
    fn default() -> Self {
        // IINA v1.5.0 leaves both text overrides empty and routes RTSP over TCP.
        Self {
            user_agent: String::new(),
            http_proxy: String::new(),
            rtsp_transport: RtspTransport::Tcp,
        }
    }
}

impl Connection {
    pub fn validate(&self) -> Result<(), PreferenceError> {
        validate_user_agent(&self.user_agent)?;
        if self.http_proxy.contains('\0') {
            return Err(PreferenceError::new(
                "network",
                "HTTP proxy cannot contain a NUL character",
            ));
        }
        Ok(())
    }

    /// Empty overrides stay unset so libmpv retains its own defaults.
    pub fn engine_options(&self) -> Result<Vec<(String, String)>, PreferenceError> {
        self.validate()?;
        let mut options = Vec::with_capacity(3);
        if !self.user_agent.is_empty() {
            options.push(("user-agent".into(), self.user_agent.clone()));
        }
        if !self.http_proxy.is_empty() {
            options.push(("http-proxy".into(), self.http_proxy.clone()));
        }
        options.push((
            "rtsp-transport".into(),
            self.rtsp_transport.native_value().into(),
        ));
        Ok(options)
    }
}

fn validate_user_agent(value: &str) -> Result<(), PreferenceError> {
    if value.contains('\0') {
        return Err(PreferenceError::new(
            "network",
            "User agent cannot contain a NUL character",
        ));
    }
    Ok(())
}

/// Network values libmpv can apply to an open engine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveConnection {
    pub user_agent: Option<String>,
    pub rtsp_transport: Option<RtspTransport>,
}

impl LiveConnection {
    pub fn commands(&self) -> Result<Vec<Vec<String>>, PreferenceError> {
        let mut commands = Vec::with_capacity(2);
        // IINA leaves an open engine's current agent in place when the field is cleared.
        if let Some(agent) = self.user_agent.as_deref().filter(|value| !value.is_empty()) {
            validate_user_agent(agent)?;
            commands.push(vec!["set".into(), "user-agent".into(), agent.into()]);
        }
        if let Some(transport) = self.rtsp_transport {
            commands.push(vec![
                "set".into(),
                "rtsp-transport".into(),
                transport.native_value().into(),
            ]);
        }
        Ok(commands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_options_keep_defaults_and_apply_explicit_overrides() {
        assert_eq!(
            Connection::default().engine_options().unwrap(),
            vec![("rtsp-transport".into(), "tcp".into())]
        );
        let preferences = Connection {
            user_agent: "Riina test agent".into(),
            http_proxy: "http://proxy.example:8080".into(),
            rtsp_transport: RtspTransport::Udp,
        };
        assert_eq!(
            preferences.engine_options().unwrap(),
            vec![
                ("user-agent".into(), "Riina test agent".into()),
                ("http-proxy".into(), "http://proxy.example:8080".into()),
                ("rtsp-transport".into(), "udp".into()),
            ]
        );
        assert!(
            Connection {
                user_agent: "bad\0header".into(),
                ..Connection::default()
            }
            .validate()
            .is_err()
        );
    }
}

pub const MAX_CACHE_WAIT_SECS: f64 = f32::MAX as f64;
pub const MAX_CACHE_PREFETCH_SECS: u64 = i64::MAX as u64;
// Pinned libmpv caps byte-sized options at 2^62 bytes on the 64-bit targets.
pub const MAX_CACHE_BUFFER_KIB: u64 = 1 << 52;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cache {
    pub enabled: bool,
    pub pause_initial: bool,
    #[serde(deserialize_with = "read_cache_wait")]
    pub pause_wait_secs: f64,
    #[serde(deserialize_with = "read_cache_integer")]
    pub prefetch_secs: u64,
    #[serde(deserialize_with = "read_cache_integer")]
    pub buffer_size_kib: u64,
    pub show_buffering_throbber: bool,
    pub show_seeking_throbber: bool,
}

fn read_cache_wait<'de, D: serde::Deserializer<'de>>(input: D) -> Result<f64, D::Error> {
    let value = f64::deserialize(input)?;
    // The JSON parser can round the serialized engine limit up by one ULP.
    Ok(if value == MAX_CACHE_WAIT_SECS.next_up() {
        MAX_CACHE_WAIT_SECS
    } else {
        value
    })
}

fn read_cache_integer<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Number {
        Integer(u64),
        Legacy(f64),
    }

    match Number::deserialize(input)? {
        Number::Integer(value) => Ok(value),
        // Existing profiles wrote these values as floats within this range.
        Number::Legacy(value)
            if (0.0..=2_000_000_000.0).contains(&value) && value.fract() == 0.0 =>
        {
            Ok(value as u64)
        }
        Number::Legacy(_) => Err(serde::de::Error::custom("Expected a whole cache value")),
    }
}

impl Default for Cache {
    fn default() -> Self {
        // IINA v1.5.0 defaults; preserve the same engine cache behavior on first launch.
        Self {
            enabled: true,
            pause_initial: false,
            pause_wait_secs: 1.0,
            prefetch_secs: 36_000,
            buffer_size_kib: 153_600,
            show_buffering_throbber: true,
            show_seeking_throbber: true,
        }
    }
}

impl Cache {
    pub fn validate(&self) -> Result<(), PreferenceError> {
        if !(0.0..=MAX_CACHE_WAIT_SECS).contains(&self.pause_wait_secs) {
            return Err(PreferenceError::new(
                "network_cache",
                "Buffer-before-start duration is out of range",
            ));
        }
        if self.prefetch_secs > MAX_CACHE_PREFETCH_SECS {
            return Err(PreferenceError::new(
                "network_cache",
                "Prefetch duration is out of range",
            ));
        }
        if self.buffer_size_kib > MAX_CACHE_BUFFER_KIB {
            return Err(PreferenceError::new(
                "network_cache",
                "Cache buffer size is out of range",
            ));
        }
        Ok(())
    }

    pub fn commands(&self) -> Result<Vec<Vec<String>>, PreferenceError> {
        Ok(self
            .engine_options()?
            .into_iter()
            .map(|(name, value)| vec!["set".into(), name, value])
            .collect())
    }

    pub fn engine_options(&self) -> Result<Vec<(String, String)>, PreferenceError> {
        self.validate()?;
        Ok(vec![
            (
                "cache".into(),
                if self.enabled { "yes" } else { "no" }.into(),
            ),
            (
                "cache-pause-initial".into(),
                if self.pause_initial { "yes" } else { "no" }.into(),
            ),
            ("cache-pause-wait".into(), self.pause_wait_secs.to_string()),
            ("cache-secs".into(), self.prefetch_secs.to_string()),
            (
                "demuxer-max-bytes".into(),
                format!("{}KiB", self.buffer_size_kib),
            ),
        ])
    }
}
