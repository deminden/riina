//! The one place where host failures become JavaScript exceptions.
use std::fmt::Display;

/// The plugin call whose input could not be accepted, as the exception names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum JsContext {
    Core,
    PluginFile,
    PluginMessage,
    Mpv,
    MpvHook,
    Http,
    Menu,
    Sidebar,
    Overlay,
    OverlayPermission,
    Preferences,
    StandaloneWindow,
    Timer,
    Utils,
    WebSocket,
    Input,
    Playlist,
    PackageModule,
    EntryPath,
    EventName,
    EventListener,
    ObservationRegistry,
    ObservationLimit,
    ObservationQueue,
    Json,
}

/// The source and target names in rquickjs's conversion-error text.
struct Conversion {
    from: &'static str,
    to: &'static str,
}

impl JsContext {
    const fn conversion(self) -> Conversion {
        let (from, to) = match self {
            Self::Core => ("iina.core", "a valid permitted player command"),
            Self::PluginFile => ("plugin file", "an allowed plugin path"),
            Self::PluginMessage => ("plugin message", "valid bounded message"),
            Self::Mpv => ("iina.mpv", "valid player operation"),
            Self::MpvHook => ("iina.mpv.addHook", "mpv hook"),
            Self::Http => ("HTTP request", "valid allowed request"),
            Self::Menu => ("menu request", "valid plugin menu"),
            Self::Sidebar => ("sidebar request", "valid sidebar effect"),
            Self::Overlay => ("overlay request", "valid overlay effect"),
            Self::OverlayPermission => ("plugin permission", "video overlay"),
            Self::Preferences => ("iina.preferences", "an available plugin preference"),
            Self::StandaloneWindow => ("iina.standaloneWindow", "window"),
            Self::Timer => ("timer delay", "finite delay up to one day"),
            Self::Utils => ("iina.utils", "utility"),
            Self::WebSocket => ("iina.ws", "WebSocket operation"),
            Self::Input => ("iina.input", "input binding"),
            Self::Playlist => ("iina.playlist", "an available player snapshot"),
            Self::PackageModule => ("require", "package-local module"),
            Self::EntryPath => ("require", "entry path"),
            Self::EventName => ("event name", "iina.* or mpv.* event"),
            Self::EventListener => ("event listener", "available subscription registry"),
            Self::ObservationRegistry => ("mpv property", "available observation registry"),
            Self::ObservationLimit => {
                ("mpv property", "at most 128 observed properties per plugin")
            }
            Self::ObservationQueue => ("mpv property", "available observation request queue"),
            Self::Json => ("string", "JSON"),
        };
        Conversion { from, to }
    }

    /// Convert a host failure into the exception a plugin sees.
    pub(super) fn error(self, error: impl Display) -> rquickjs::Error {
        let Conversion { from, to } = self.conversion();
        rquickjs::Error::new_from_js_message(from, to, error.to_string())
    }
}
