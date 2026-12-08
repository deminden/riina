use super::{Control, Section, control};

pub(super) const NETWORK: &[Control] = &[
    control(
        Section::Cache,
        "Prefetch and buffer network data",
        "cache buffer networking download",
    ),
    control(
        Section::Cache,
        "Buffer before starting playback",
        "startup initial wait buffering",
    ),
    control(
        Section::Cache,
        "Seconds to buffer before restarting",
        "cache wait seconds threshold",
    ),
    control(
        Section::Cache,
        "Seconds to prefetch",
        "network cache seconds duration",
    ),
    control(
        Section::Cache,
        "Cache buffer size (KiB)",
        "memory size bytes",
    ),
    control(
        Section::Cache,
        "Show throbber when buffering",
        "spinner loading progress",
    ),
    control(
        Section::Cache,
        "Show throbber when seeking",
        "spinner loading progress",
    ),
    control(Section::Page, "Network", "preferences"),
    control(
        Section::Network,
        "User agent",
        "browser client header http request",
    ),
    control(Section::Network, "HTTP proxy", "proxy server address"),
    control(
        Section::Network,
        "RTSP transport",
        "lavf tcp udp http stream",
    ),
    control(
        Section::OnlineVideos,
        "Enable mpv's youtube-dl script",
        "online video youtube yt-dlp extractor streaming",
    ),
    control(
        Section::OnlineVideos,
        "Custom youtube-dl path",
        "directory executable binary folder yt-dlp",
    ),
    control(
        Section::OnlineVideos,
        "Raw options",
        "youtube-dl yt-dlp format key value",
    ),
];

pub(super) const CONTROL: &[Control] = &[
    control(Section::Page, "Control", "preferences"),
    control(
        Section::Trackpad,
        "Pinch to",
        "gesture trackpad zoom resize",
    ),
    control(
        Section::Trackpad,
        "Force Touch to",
        "trackpad hard press pressure",
    ),
    control(Section::Mouse, "Single click to", "mouse button one"),
    control(Section::Mouse, "Double click to", "mouse button two"),
    control(
        Section::Mouse,
        "Right click to",
        "mouse secondary button context",
    ),
    control(Section::Mouse, "Middle click to", "mouse wheel button"),
    control(
        Section::Mouse,
        "Accepts first mouse click when not focused",
        "inactive background focus click-through",
    ),
    control(
        Section::Scroll,
        "Scroll vertically to",
        "mouse wheel up down",
    ),
    control(
        Section::Scroll,
        "Scroll horizontally to",
        "mouse wheel left right",
    ),
    control(
        Section::ScrollingSensitivity,
        "Seek type",
        "keyframe exact auto",
    ),
    control(
        Section::ScrollingSensitivity,
        "Sensitivity for normal seek",
        "relative seek amount skip step",
    ),
    control(
        Section::ScrollingSensitivity,
        "Sensitivity for speed",
        "scroll playback speed",
    ),
    control(
        Section::ScrollingSensitivity,
        "Sensitivity for volume",
        "scroll audio volume",
    ),
];

pub(super) const KEY_BINDINGS: &[Control] = &[
    control(Section::Page, "Key Bindings", "keyboard shortcuts hotkeys"),
    control(
        Section::Page,
        "Use system media control",
        "multimedia keys now playing remote",
    ),
    control(
        Section::Page,
        "Key binding set",
        "profile keyboard preset configuration",
    ),
    control(
        Section::Page,
        "Display raw values",
        "show literal mpv input command",
    ),
];

pub(super) const ADVANCED: &[Control] = &[
    control(Section::Page, "Advanced", "preferences"),
    control(
        Section::Page,
        "Enable advanced settings",
        "restart mpv options logging",
    ),
    control(Section::Logging, "Log level", "verbose debug warning error"),
    control(
        Section::Logging,
        "Enable logging to file",
        "log directory viewer",
    ),
    control(
        Section::Logging,
        "Open the log viewer",
        "view diagnostics player logs",
    ),
    control(Section::MpvSettings, "Use mpv's OSD", "on screen display"),
    control(
        Section::MpvSettings,
        "Use config directory",
        "mpv folder configuration",
    ),
    control(
        Section::MpvSettings,
        "Additional mpv options",
        "custom option key value",
    ),
];

pub(super) const PLUGINS: &[Control] = &[
    control(Section::Page, "Plugins", "extensions"),
    control(
        Section::Page,
        "Get Plugins…",
        "add install github repository",
    ),
    control(
        Section::Page,
        "Install Local Package…",
        "import iinaplgz archive file",
    ),
    control(
        Section::Page,
        "Check for plugin updates",
        "refresh installed addons versions",
    ),
];

pub(super) const UTILITIES: &[Control] = &[
    control(Section::Page, "Utilities", "tools"),
    control(
        Section::DefaultApplication,
        "Set Riina as the Default Application",
        "file associations default media player",
    ),
    control(
        Section::RestoreAlerts,
        "Restore Suppressed Alerts",
        "reset hidden notifications do not show again",
    ),
    control(
        Section::ClearCache,
        "Clear Saved Playback Progress",
        "watch later resume position delete",
    ),
    control(
        Section::ClearCache,
        "Clear Playback History",
        "recent files playback history",
    ),
    control(
        Section::ClearCache,
        "Clear Thumbnail Cache",
        "thumbnails preview cache",
    ),
    control(
        Section::BrowserExtensions,
        "Get Browser Extensions for Riina",
        "browser extension open links current webpage",
    ),
];
