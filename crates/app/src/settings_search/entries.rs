//! Search entries for controls visible in Settings.

mod general;
mod interface;
mod other;
mod playback;

#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub(super) page_index: i32,
    pub(super) page: &'static str,
    pub(super) section: Section,
    pub(super) title: &'static str,
    pub(super) terms: &'static str,
    pub(super) availability: Availability,
}

/// A Settings section heading. Its label is the English text shown and translated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Section {
    /// Controls listed directly under the page title.
    Page,
    Behavior,
    History,
    Playlist,
    Screenshots,
    Appearance,
    Window,
    OnScreenController,
    OnScreenDisplay,
    PictureInPicture,
    ThumbnailPreview,
    Accessibility,
    Cache,
    Network,
    OnlineVideos,
    Trackpad,
    Mouse,
    Scroll,
    ScrollingSensitivity,
    Logging,
    MpvSettings,
    DefaultApplication,
    RestoreAlerts,
    ClearCache,
    BrowserExtensions,
    Decoding,
    LiveText,
    ColorAndHdr,
    Hardware,
    Volume,
    Other,
    AutoLoad,
    AssSubtitles,
    TextSubtitles,
    Position,
    OnlineSubtitles,
}

impl Section {
    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Page => "",
            Self::Behavior => "Behavior",
            Self::History => "History",
            Self::Playlist => "Playlist",
            Self::Screenshots => "Screenshots",
            Self::Appearance => "Appearance",
            Self::Window => "Window",
            Self::OnScreenController => "On-Screen Controller",
            Self::OnScreenDisplay => "On-Screen Display",
            Self::PictureInPicture => "Picture-in-Picture",
            Self::ThumbnailPreview => "Thumbnail Preview",
            Self::Accessibility => "Accessibility",
            Self::Cache => "Cache",
            Self::Network => "Network",
            Self::OnlineVideos => "Online Videos (yt-dlp)",
            Self::Trackpad => "Trackpad",
            Self::Mouse => "Mouse",
            Self::Scroll => "Scroll",
            Self::ScrollingSensitivity => "Scrolling sensitivity",
            Self::Logging => "Logging",
            Self::MpvSettings => "mpv Settings",
            Self::DefaultApplication => "Default Application",
            Self::RestoreAlerts => "Restore Alerts",
            Self::ClearCache => "Clear Cache",
            Self::BrowserExtensions => "Browser Extensions",
            Self::Decoding => "Decoding",
            Self::LiveText => "Live Text",
            Self::ColorAndHdr => "Color and HDR",
            Self::Hardware => "Hardware",
            Self::Volume => "Volume",
            Self::Other => "Other",
            Self::AutoLoad => "Auto Load",
            Self::AssSubtitles => "ASS Subtitles",
            Self::TextSubtitles => "Text Subtitles",
            Self::Position => "Position",
            Self::OnlineSubtitles => "Online Subtitles",
        }
    }
}

/// When Settings shows a control, so search hides what the window hides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Availability {
    Always,
    MacOnly,
    LiveText,
    DedicatedGpu,
    InactivePause,
    SuspendPause,
    /// Shown while the online subtitle provider at this position is selected.
    SubtitleProvider(i32),
}

impl Entry {
    /// Resolve within a page and section so repeated labels keep their own parent.
    pub(super) fn parent_title(&self, title: &str) -> Option<&'static str> {
        Some(match (self.page_index, self.section, title) {
            (0, Section::Behavior, "Pause" | "Enter fullscreen") => "When media is opened",
            (
                0,
                Section::Behavior,
                "Show playlist in Music Mode" | "Show album artwork in Music Mode",
            ) => "Automatically switch to Music Mode",
            (
                0,
                Section::Behavior,
                "Play when entering fullscreen"
                | "Pause when leaving fullscreen"
                | "Window becomes inactive/active"
                | "Minimized/un-minimized"
                | "Pause when machine goes to sleep",
            ) => "Pause/resume when",
            (
                0,
                Section::Behavior,
                "Group media in playlist when opening multiple files at once"
                | "Allow opening the same file in multiple windows",
            ) => "Always open media in new window",
            (0, Section::Behavior, "Allow screen saver for audio playback") => {
                "Prevent screen saver"
            }
            (0, Section::Behavior, "Update check interval" | "Receive beta updates") => {
                "Check for updates automatically"
            }
            (0, Section::History, "Track all played files in \"Open Recent\" menu") => {
                "Enable \"Open Recent\" menu"
            }
            (0, Section::Playlist, "Only in Music Mode") => {
                "Show artist and track name for audio files when available"
            }
            (1, Section::OnScreenController, "Base remaining time on playback speed") => {
                "Show remaining time instead of total duration"
            }
            (
                1,
                Section::OnScreenDisplay,
                "Suppress file-start messages"
                | "Suppress pause and resume messages"
                | "Suppress seek messages"
                | "Suppress speed messages",
            ) => "Suppress messages for:",
            (
                1,
                Section::ThumbnailPreview,
                "Maximum cache size"
                | "Generate previews for files on remote volumes"
                | "Thumbnail width",
            ) => "Enable thumbnail preview",
            (1, Section::PictureInPicture, "Only for video files") => {
                "Toggle by minimizing the window"
            }
            (2, Section::ColorAndHdr, "Override target peak" | "Tone mapping algorithm") => {
                "Tone Mapping"
            }
            (2, Section::ColorAndHdr, "Override tone-mapping parameter") => {
                "Tone mapping algorithm"
            }
            (3, Section::Hardware, "AC-3" | "DTS" | "DTS-HD" | "E-AC-3" | "TrueHD") => {
                "S/PDIF output"
            }
            (3, Section::Volume, "ReplayGain preamp (dB)" | "Allow gain to clip") => "ReplayGain",
            (4, Section::AutoLoad, "Priority keywords" | "Search paths") => "Advanced",
            (4, Section::TextSubtitles, "Blur" | "Font spacing") => "Other styles",
            (4, Section::OnlineSubtitles, "Assrt.net token" | "OpenSubtitles API key") => {
                "Subtitle provider"
            }
            (
                5,
                Section::Cache,
                "Buffer before starting playback"
                | "Seconds to buffer before restarting"
                | "Seconds to prefetch"
                | "Cache buffer size (KiB)",
            ) => "Prefetch and buffer network data",
            (5, Section::OnlineVideos, "Custom youtube-dl path" | "Raw options") => {
                "Enable mpv's youtube-dl script"
            }
            _ => return None,
        })
    }
}

struct Control {
    section: Section,
    title: &'static str,
    terms: &'static str,
    availability: Availability,
}

const fn control(section: Section, title: &'static str, terms: &'static str) -> Control {
    Control {
        section,
        title,
        terms,
        availability: Availability::Always,
    }
}

impl Control {
    /// Show the control in search only when `availability` holds.
    const fn shown(self, availability: Availability) -> Self {
        Self {
            availability,
            ..self
        }
    }
}

struct Page {
    title: &'static str,
    controls: &'static [Control],
}

impl Page {
    const fn new(title: &'static str, controls: &'static [Control]) -> Self {
        Self { title, controls }
    }
}

// The order matches the Settings sidebar and defines the search target IDs.
const PAGES: &[Page] = &[
    Page::new("General", general::GENERAL),
    Page::new("Interface", interface::INTERFACE),
    Page::new("Video", playback::VIDEO),
    Page::new("Audio", playback::AUDIO),
    Page::new("Subtitles", playback::SUBTITLES),
    Page::new("Network", other::NETWORK),
    Page::new("Control", other::CONTROL),
    Page::new("Key Bindings", other::KEY_BINDINGS),
    Page::new("Advanced", other::ADVANCED),
    Page::new("Plugins", other::PLUGINS),
    Page::new("Utilities", other::UTILITIES),
];

pub(super) fn all() -> impl Iterator<Item = Entry> {
    PAGES.iter().enumerate().flat_map(|(page_index, page)| {
        page.controls.iter().map(move |control| Entry {
            page_index: page_index as i32,
            page: page.title,
            section: control.section,
            title: control.title,
            terms: control.terms,
            availability: control.availability,
        })
    })
}
