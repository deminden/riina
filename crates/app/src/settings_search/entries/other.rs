use super::{Control, control};

pub(super) const NETWORK: &[Control] = &[
    control(
        "Cache",
        "Prefetch and buffer network data",
        "cache buffer networking download",
    ),
    control(
        "Cache",
        "Buffer before starting playback",
        "startup initial wait buffering",
    ),
    control(
        "Cache",
        "Seconds to buffer before restarting",
        "cache wait seconds threshold",
    ),
    control(
        "Cache",
        "Seconds to prefetch",
        "network cache seconds duration",
    ),
    control("Cache", "Cache buffer size (KiB)", "memory size bytes"),
    control(
        "Cache",
        "Show throbber when buffering",
        "spinner loading progress",
    ),
    control(
        "Cache",
        "Show throbber when seeking",
        "spinner loading progress",
    ),
    control("", "Network", "preferences"),
    control(
        "Network",
        "User agent",
        "browser client header http request",
    ),
    control("Network", "HTTP proxy", "proxy server address"),
    control("Network", "RTSP transport", "lavf tcp udp http stream"),
    control(
        "Online Videos (yt-dlp)",
        "Enable mpv's youtube-dl script",
        "online video youtube yt-dlp extractor streaming",
    ),
    control(
        "Online Videos (yt-dlp)",
        "Custom youtube-dl path",
        "directory executable binary folder yt-dlp",
    ),
    control(
        "Online Videos (yt-dlp)",
        "Raw options",
        "youtube-dl yt-dlp format key value",
    ),
];

pub(super) const CONTROL: &[Control] = &[
    control("", "Control", "preferences"),
    control("Trackpad", "Pinch to", "gesture trackpad zoom resize"),
    control("Trackpad", "Force Touch to", "trackpad hard press pressure"),
    control("Mouse", "Single click to", "mouse button one"),
    control("Mouse", "Double click to", "mouse button two"),
    control("Mouse", "Right click to", "mouse secondary button context"),
    control("Mouse", "Middle click to", "mouse wheel button"),
    control(
        "Mouse",
        "Accepts first mouse click when not focused",
        "inactive background focus click-through",
    ),
    control("Scroll", "Scroll vertically to", "mouse wheel up down"),
    control("Scroll", "Scroll horizontally to", "mouse wheel left right"),
    control("Scrolling sensitivity", "Seek type", "keyframe exact auto"),
    control(
        "Scrolling sensitivity",
        "Sensitivity for normal seek",
        "relative seek amount skip step",
    ),
    control(
        "Scrolling sensitivity",
        "Sensitivity for speed",
        "scroll playback speed",
    ),
    control(
        "Scrolling sensitivity",
        "Sensitivity for volume",
        "scroll audio volume",
    ),
];

pub(super) const KEY_BINDINGS: &[Control] = &[
    control("", "Key Bindings", "keyboard shortcuts hotkeys"),
    control(
        "",
        "Use system media control",
        "multimedia keys now playing remote",
    ),
    control(
        "",
        "Key binding set",
        "profile keyboard preset configuration",
    ),
    control("", "Display raw values", "show literal mpv input command"),
];

pub(super) const ADVANCED: &[Control] = &[
    control("", "Advanced", "preferences"),
    control(
        "",
        "Enable advanced settings",
        "restart mpv options logging",
    ),
    control("Logging", "Log level", "verbose debug warning error"),
    control("Logging", "Enable logging to file", "log directory viewer"),
    control(
        "Logging",
        "Open the log viewer",
        "view diagnostics player logs",
    ),
    control("mpv Settings", "Use mpv's OSD", "on screen display"),
    control(
        "mpv Settings",
        "Use config directory",
        "mpv folder configuration",
    ),
    control(
        "mpv Settings",
        "Additional mpv options",
        "custom option key value",
    ),
];

pub(super) const PLUGINS: &[Control] = &[
    control("", "Plugins", "extensions"),
    control("", "Get Plugins…", "add install github repository"),
    control("", "Install Local Package…", "import iinaplgz archive file"),
    control(
        "",
        "Check for plugin updates",
        "refresh installed addons versions",
    ),
];

pub(super) const UTILITIES: &[Control] = &[
    control("", "Utilities", "tools"),
    control(
        "Default Application",
        "Set Riina as the Default Application",
        "file associations default media player",
    ),
    control(
        "Restore Alerts",
        "Restore Suppressed Alerts",
        "reset hidden notifications do not show again",
    ),
    control(
        "Clear Cache",
        "Clear Saved Playback Progress",
        "watch later resume position delete",
    ),
    control(
        "Clear Cache",
        "Clear Playback History",
        "recent files playback history",
    ),
    control(
        "Clear Cache",
        "Clear Thumbnail Cache",
        "thumbnails preview cache",
    ),
    control(
        "Browser Extensions",
        "Get Browser Extensions for Riina",
        "browser extension open links current webpage",
    ),
];
