//! Plugin overlay state and validation shared across the platform webviews.
use super::is_package_relative_path;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub(super) const MAX_OVERLAY_TEXT_BYTES: usize = 1024 * 1024;
const MAX_OVERLAY_MESSAGE_NAME_BYTES: usize = 256;

/// Commands crossing from the isolated plugin runtime to a platform webview.
/// The core owns state transitions; a native adapter owns rendering and input.
#[derive(Debug, Clone, PartialEq)]
pub enum OverlayEffect {
    LoadPluginFile(PathBuf),
    EnterSimpleMode,
    Show,
    Hide,
    SetOpacity(f64),
    SetStyle(String),
    SetContent(String),
    SetClickable(bool),
    PostMessage {
        name: String,
        data: serde_json::Value,
    },
    DeliverMessage {
        name: String,
        data: serde_json::Value,
    },
    ListenMessage(String),
}

/// Per-plugin overlay state stays platform-neutral so Windows, macOS and Linux
/// webview adapters observe identical visibility and message semantics.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayState {
    loaded: bool,
    visible: bool,
    opacity: f64,
    clickable: bool,
    simple_mode: bool,
    message_listeners: BTreeSet<String>,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self {
            loaded: false,
            visible: false,
            opacity: 1.0,
            clickable: false,
            simple_mode: false,
            message_listeners: BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum OverlayIntent {
    LoadFile(PathBuf),
    SimpleMode,
    Show,
    Hide,
    SetOpacity(f64),
    SetStyle(String),
    SetContent(String),
    SetClickable(bool),
    PostMessage {
        name: String,
        data: serde_json::Value,
    },
    OnMessage(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginSurfaceError {
    Opacity,
    Path,
    ContentSize,
    MessageName,
    MessageSize,
    MessageEncoding(String),
}

impl std::fmt::Display for PluginSurfaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Opacity => "Overlay opacity must be a finite number",
            Self::Path => "Overlay files must use a safe relative plugin path",
            Self::ContentSize => "Overlay style or content exceeds the 1 MiB limit",
            Self::MessageName => "Overlay message names must contain 1–256 UTF-8 bytes",
            Self::MessageSize => "Overlay message data exceeds the 1 MiB limit",
            Self::MessageEncoding(error) => error,
        })
    }
}

impl std::error::Error for PluginSurfaceError {}

impl OverlayState {
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn opacity(&self) -> f64 {
        self.opacity
    }

    pub fn is_clickable(&self) -> bool {
        self.clickable
    }

    /// Apply one permission-checked plugin request and return work for the
    /// platform webview. File containment is rechecked by that adapter.
    pub fn apply(
        &mut self,
        intent: OverlayIntent,
    ) -> Result<Vec<OverlayEffect>, PluginSurfaceError> {
        let effect = match intent {
            OverlayIntent::LoadFile(path) => {
                validate_plugin_relative_path(&path)?;
                self.loaded = true;
                self.simple_mode = false;
                self.message_listeners.clear();
                Some(OverlayEffect::LoadPluginFile(path))
            }
            OverlayIntent::SimpleMode => {
                if self.simple_mode {
                    None
                } else {
                    self.loaded = true;
                    self.simple_mode = true;
                    self.message_listeners.clear();
                    Some(OverlayEffect::EnterSimpleMode)
                }
            }
            OverlayIntent::Show if self.loaded => {
                self.visible = true;
                Some(OverlayEffect::Show)
            }
            OverlayIntent::Hide if self.loaded => {
                self.visible = false;
                Some(OverlayEffect::Hide)
            }
            OverlayIntent::SetOpacity(opacity) if self.loaded => {
                if !opacity.is_finite() {
                    return Err(PluginSurfaceError::Opacity);
                }
                self.opacity = opacity.clamp(0.0, 1.0);
                Some(OverlayEffect::SetOpacity(self.opacity))
            }
            OverlayIntent::SetStyle(style) if self.loaded && self.simple_mode => {
                validate_overlay_text(&style)?;
                Some(OverlayEffect::SetStyle(style))
            }
            OverlayIntent::SetContent(content) if self.loaded && self.simple_mode => {
                validate_overlay_text(&content)?;
                Some(OverlayEffect::SetContent(content))
            }
            OverlayIntent::SetClickable(clickable) => {
                self.clickable = clickable;
                Some(OverlayEffect::SetClickable(clickable))
            }
            OverlayIntent::PostMessage { name, data } if self.loaded => {
                validate_message_name(&name)?;
                validate_message_data(&data)?;
                Some(OverlayEffect::PostMessage { name, data })
            }
            OverlayIntent::OnMessage(name) if self.loaded => {
                validate_message_name(&name)?;
                if self.message_listeners.insert(name.clone()) {
                    Some(OverlayEffect::ListenMessage(name))
                } else {
                    None
                }
            }
            // IINA's show/hide/opacity/message calls before a document is loaded
            // are no-ops; style and content require the simple-mode document.
            OverlayIntent::Show
            | OverlayIntent::Hide
            | OverlayIntent::SetOpacity(_)
            | OverlayIntent::PostMessage { .. }
            | OverlayIntent::OnMessage(_)
            | OverlayIntent::SetStyle(_)
            | OverlayIntent::SetContent(_) => None,
        };
        Ok(effect.into_iter().collect())
    }

    /// Deliver only messages for names this plugin explicitly subscribed to.
    pub fn receive_message(
        &self,
        name: String,
        data: serde_json::Value,
    ) -> Result<Option<OverlayEffect>, PluginSurfaceError> {
        validate_message_name(&name)?;
        validate_message_data(&data)?;
        Ok(self
            .message_listeners
            .contains(&name)
            .then_some(OverlayEffect::DeliverMessage { name, data }))
    }
}

pub(crate) fn validate_plugin_relative_path(path: &Path) -> Result<(), PluginSurfaceError> {
    if !is_package_relative_path(path) {
        return Err(PluginSurfaceError::Path);
    }
    Ok(())
}

pub(crate) fn validate_overlay_text(value: &str) -> Result<(), PluginSurfaceError> {
    if value.len() > MAX_OVERLAY_TEXT_BYTES {
        return Err(PluginSurfaceError::ContentSize);
    }
    Ok(())
}

pub(crate) fn validate_message_name(name: &str) -> Result<(), PluginSurfaceError> {
    if name.is_empty() || name.len() > MAX_OVERLAY_MESSAGE_NAME_BYTES {
        return Err(PluginSurfaceError::MessageName);
    }
    Ok(())
}

pub(crate) fn validate_message_data(data: &serde_json::Value) -> Result<(), PluginSurfaceError> {
    checked_message_size(data).map(drop)
}

pub(crate) fn checked_message_size(data: &serde_json::Value) -> Result<usize, PluginSurfaceError> {
    let bytes = serde_json::to_vec(data)
        .map_err(|error| PluginSurfaceError::MessageEncoding(error.to_string()))?;
    if bytes.len() > MAX_OVERLAY_TEXT_BYTES {
        return Err(PluginSurfaceError::MessageSize);
    }
    Ok(bytes.len())
}
