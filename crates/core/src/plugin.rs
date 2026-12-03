//! Validated plugin metadata shared by installation, permissions and runtime setup.

mod network;
mod overlay;

pub use network::{
    NetworkGrant, network_address_is_restricted, network_host_is_restricted, network_url_allowed,
    network_url_grant,
};
pub use overlay::{OverlayEffect, OverlayIntent, OverlayState, PluginSurfaceError};
pub(crate) use overlay::{
    checked_message_size, validate_message_data, validate_message_name, validate_overlay_text,
    validate_plugin_relative_path,
};
use serde::Deserialize;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Author {
    pub name: String,
    pub email: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    NetworkRequest,
    NetworkListener,
    ShowOsd,
    ShowAlert,
    VideoOverlay,
    FileSystem,
    ProcessExecution,
    OpenExternal,
}

/// Typed operations accepted by IINA's `core.window` plugin proxy.
#[derive(Debug, Clone, PartialEq)]
pub enum WindowAction {
    SetFrame {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    SetFullscreen(bool),
    SetPictureInPicture(bool),
    SetOnTop(bool),
    SetSidebar(Option<String>),
    SetMiniaturized(bool),
    Quit,
}

impl Permission {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "network-request" => Some(Self::NetworkRequest),
            "network-listener" => Some(Self::NetworkListener),
            "show-osd" => Some(Self::ShowOsd),
            "show-alert" => Some(Self::ShowAlert),
            "video-overlay" => Some(Self::VideoOverlay),
            "file-system" => Some(Self::FileSystem),
            "process-execution" => Some(Self::ProcessExecution),
            "open-external" => Some(Self::OpenExternal),
            _ => None,
        }
    }

    pub const fn is_dangerous(self) -> bool {
        matches!(
            self,
            Self::NetworkRequest
                | Self::NetworkListener
                | Self::FileSystem
                | Self::ProcessExecution
                | Self::OpenExternal
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub identifier: String,
    pub version: String,
    pub author: Author,
    pub description: Option<String>,
    pub entry: PathBuf,
    pub global_entry: Option<PathBuf>,
    pub permissions: Vec<String>,
    pub allowed_domains: Vec<String>,
    pub github_repo: Option<String>,
    pub github_version: Option<u64>,
    pub sidebar_tab_name: Option<String>,
    pub subtitle_providers: Vec<SubtitleProvider>,
    pub preferences_page: Option<PathBuf>,
    pub help_page: Option<HelpPage>,
    pub preference_defaults: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpPage {
    Package(PathBuf),
    Remote(url::Url),
}

impl HelpPage {
    fn parse(value: &str) -> Option<Self> {
        if value.contains(':') {
            return plugin_web_link(value).map(Self::Remote);
        }
        optional_package_path(value).map(Self::Package)
    }
}

pub fn plugin_web_link(value: &str) -> Option<url::Url> {
    let (_, authority) = value.split_once("://")?;
    if value.trim() != value
        || value.chars().any(char::is_control)
        || authority.starts_with(['/', '\\'])
    {
        return None;
    }
    let url = url::Url::parse(value).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

fn optional_package_path(path: &str) -> Option<PathBuf> {
    if path.contains([':', '\\', '\0']) {
        return None;
    }
    safe_relative_path(path).ok()
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SubtitleProvider {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
struct RawManifest {
    name: String,
    identifier: String,
    version: String,
    author: RawAuthor,
    entry: String,
    #[serde(rename = "globalEntry")]
    global_entry: Option<String>,
    description: Option<String>,
    permissions: Option<Vec<String>>,
    #[serde(rename = "allowedDomains")]
    allowed_domains: Option<Vec<String>>,
    #[serde(rename = "ghRepo")]
    github_repo: Option<String>,
    #[serde(rename = "ghVersion")]
    github_version: Option<u64>,
    #[serde(rename = "sidebarTab")]
    sidebar_tab: Option<serde_json::Value>,
    #[serde(rename = "subtitleProviders")]
    subtitle_providers: Option<serde_json::Value>,
    #[serde(rename = "preferencesPage")]
    preferences_page: Option<serde_json::Value>,
    #[serde(rename = "helpPage")]
    help_page: Option<serde_json::Value>,
    #[serde(rename = "preferenceDefaults")]
    preference_defaults: Option<serde_json::Value>,
    localized: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct RawAuthor {
    name: String,
    email: Option<String>,
    url: Option<String>,
}

mod manifest_error;
pub use manifest_error::PluginManifestError;

impl Manifest {
    pub fn parse(json: &str) -> Result<Self, PluginManifestError> {
        Self::parse_with_locale(json, None)
    }

    pub fn parse_with_locale(
        json: &str,
        locale: Option<&str>,
    ) -> Result<Self, PluginManifestError> {
        let raw: RawManifest = serde_json::from_str(json).map_err(PluginManifestError::Json)?;
        let name = nonempty(raw.name, "name")?;
        let version = nonempty(raw.version, "version")?;
        let author = Author {
            name: nonempty(raw.author.name, "author.name")?,
            email: raw.author.email,
            url: raw.author.url,
        };
        if !valid_identifier(&raw.identifier) {
            return Err(PluginManifestError::Identifier);
        }
        let entry = safe_relative_path(&raw.entry)?;
        let global_entry = raw
            .global_entry
            .as_deref()
            .map(safe_relative_path)
            .transpose()?;
        if let Some(repo) = raw.github_repo.as_deref()
            && !valid_repository(repo)
        {
            return Err(PluginManifestError::Repository);
        }
        let permissions = raw.permissions.unwrap_or_default();
        let allowed_domains = raw.allowed_domains.unwrap_or_default();
        let sidebar_tab_name = parse_sidebar_tab_name(raw.sidebar_tab, raw.localized, locale)?;
        if permissions.iter().any(|value| value.trim().is_empty()) {
            return Err(PluginManifestError::Permission);
        }
        if allowed_domains
            .iter()
            .any(|domain| !valid_domain_pattern(domain))
        {
            return Err(PluginManifestError::AllowedDomain);
        }
        Ok(Self {
            name,
            identifier: raw.identifier,
            version,
            author,
            description: raw.description.filter(|value| !value.trim().is_empty()),
            entry,
            global_entry,
            permissions,
            allowed_domains,
            github_repo: raw.github_repo,
            github_version: raw.github_version,
            sidebar_tab_name,
            subtitle_providers: subtitle_providers(raw.subtitle_providers),
            preferences_page: raw
                .preferences_page
                .as_ref()
                .and_then(serde_json::Value::as_str)
                .and_then(optional_package_path),
            help_page: raw
                .help_page
                .as_ref()
                .and_then(serde_json::Value::as_str)
                .and_then(HelpPage::parse),
            preference_defaults: match raw.preference_defaults {
                Some(serde_json::Value::Object(values)) => values,
                _ => serde_json::Map::new(),
            },
        })
    }

    pub fn load_from_directory(root: &Path) -> Result<Self, PluginManifestError> {
        Self::load_from_directory_with_locale(root, None)
    }

    pub fn load_from_directory_with_locale(
        root: &Path,
        locale: Option<&str>,
    ) -> Result<Self, PluginManifestError> {
        let root = root
            .canonicalize()
            .map_err(PluginManifestError::OpenDirectory)?;
        if !root.is_dir() {
            return Err(PluginManifestError::NotDirectory);
        }
        let manifest_path = root.join("Info.json");
        let bytes = fs::read(&manifest_path).map_err(PluginManifestError::ReadManifest)?;
        let text = std::str::from_utf8(&bytes).map_err(PluginManifestError::Encoding)?;
        let mut manifest = Self::parse_with_locale(text, locale)?;
        verify_package_file(&root, &manifest.entry)?;
        if let Some(path) = manifest.global_entry.as_deref() {
            verify_package_file(&root, path)?;
        }
        // A missing optional page does not prevent the entry script from loading.
        manifest.preferences_page = manifest
            .preferences_page
            .filter(|path| verify_package_file(&root, path).is_ok());
        manifest.help_page = manifest.help_page.filter(|page| match page {
            HelpPage::Package(path) => verify_package_file(&root, path).is_ok(),
            HelpPage::Remote(_) => true,
        });
        Ok(manifest)
    }

    pub fn known_permissions(&self) -> impl Iterator<Item = Permission> + '_ {
        self.permissions
            .iter()
            .filter_map(|value| Permission::parse(value))
    }

    pub fn unknown_permissions(&self) -> impl Iterator<Item = &str> + '_ {
        self.permissions
            .iter()
            .filter(|value| Permission::parse(value).is_none())
            .map(String::as_str)
    }
}

fn subtitle_providers(value: Option<serde_json::Value>) -> Vec<SubtitleProvider> {
    let Some(serde_json::Value::Array(rows)) = value else {
        return Vec::new();
    };
    let mut seen = std::collections::BTreeSet::new();
    rows.into_iter()
        .filter_map(|row| serde_json::from_value::<SubtitleProvider>(row).ok())
        .filter(|row| {
            !row.id.trim().is_empty()
                && row.id.len() <= 128
                && !row.id.chars().any(char::is_control)
                && !row.name.trim().is_empty()
                && row.name.len() <= 256
                && !row.name.chars().any(char::is_control)
                && seen.insert(row.id.clone())
        })
        .take(32)
        .collect()
}

fn parse_sidebar_tab_name(
    value: Option<serde_json::Value>,
    localized: Option<serde_json::Value>,
    locale: Option<&str>,
) -> Result<Option<String>, PluginManifestError> {
    let base_name = value
        .as_ref()
        .and_then(|tab| tab.get("name"))
        .and_then(serde_json::Value::as_str);
    let localized_name = locale
        .and_then(|locale| localized_sidebar_entry(localized.as_ref(), locale))
        .and_then(|entry| entry.get("sidebarTab"))
        .and_then(|tab| tab.get("name"))
        .and_then(serde_json::Value::as_str);
    let Some(name) = localized_name.or(base_name) else {
        return Ok(None);
    };
    let name = name.trim();
    if name.is_empty() {
        return Ok(None);
    }
    if name.len() > 128 || name.chars().any(char::is_control) {
        return Err(PluginManifestError::SidebarName);
    }
    Ok(Some(name.to_owned()))
}

fn localized_sidebar_entry<'a>(
    localized: Option<&'a serde_json::Value>,
    locale: &str,
) -> Option<&'a serde_json::Value> {
    let localized = localized?.as_object()?;
    let locale = locale.split(['.', '@']).next()?.replace('_', "-");
    let language = locale.split('-').next()?;
    for candidate in [Some(locale.as_str()), Some(language), Some("en")]
        .into_iter()
        .flatten()
    {
        if let Some(entry) = localized.get(candidate) {
            return Some(entry);
        }
        if let Some((_, entry)) = localized
            .iter()
            .find(|(key, _)| key.split(['-', '_']).next() == Some(candidate))
        {
            return Some(entry);
        }
    }
    None
}

impl Manifest {
    /// Network access is restricted to HTTP(S) hosts listed by the plugin.
    /// Wildcard entries match subdomains only, matching IINA's manifest rules.
    pub fn allows_network_url(&self, value: &str) -> bool {
        network_url_allowed(value, &self.allowed_domains)
    }
}

fn nonempty(value: String, field: &'static str) -> Result<String, PluginManifestError> {
    if value.trim().is_empty() {
        Err(PluginManifestError::EmptyField(field))
    } else {
        Ok(value.trim().to_owned())
    }
}

fn valid_identifier(value: &str) -> bool {
    let mut segments = value.split('.');
    let Some(first) = segments.next() else {
        return false;
    };
    let valid_segment = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    };
    valid_segment(first) && segments.count() > 0 && value.split('.').all(valid_segment)
}

fn valid_repository(value: &str) -> bool {
    let mut parts = value.split('/');
    let valid_part = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    };
    parts.next().is_some_and(valid_part)
        && parts.next().is_some_and(valid_part)
        && parts.next().is_none()
}

fn valid_domain_pattern(value: &str) -> bool {
    if value == "*" {
        return true;
    }
    if network::literal_address(value).is_some() && !value.ends_with('.') {
        return true;
    }
    let domain = value.strip_prefix("*.").unwrap_or(value);
    !domain.is_empty()
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && domain.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

fn safe_relative_path(value: &str) -> Result<PathBuf, PluginManifestError> {
    let path = Path::new(value);
    if value.trim().is_empty() || !is_package_relative_path(path) {
        return Err(PluginManifestError::InvalidPath(value.to_owned()));
    }
    Ok(path.to_owned())
}

fn is_package_relative_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && !path.is_absolute()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn verify_package_file(root: &Path, relative: &Path) -> Result<(), PluginManifestError> {
    let path = root.join(relative).canonicalize().map_err(|source| {
        PluginManifestError::UnavailableFile {
            path: relative.to_owned(),
            source,
        }
    })?;
    if !path.starts_with(root) || !path.is_file() {
        return Err(PluginManifestError::OutsidePackage(relative.to_owned()));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
