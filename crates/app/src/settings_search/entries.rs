//! Search entries for controls visible in Settings.

mod general;
mod interface;
mod other;
mod playback;

#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub(super) page_index: i32,
    pub(super) page: &'static str,
    pub(super) section: &'static str,
    pub(super) title: &'static str,
    pub(super) terms: &'static str,
    pub(super) availability: Availability,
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
            (0, "Behavior", "Pause" | "Enter fullscreen") => "When media is opened",
            (0, "Behavior", "Show playlist in Music Mode" | "Show album artwork in Music Mode") => {
                "Automatically switch to Music Mode"
            }
            (
                0,
                "Behavior",
                "Play when entering fullscreen"
                | "Pause when leaving fullscreen"
                | "Window becomes inactive/active"
                | "Minimized/un-minimized"
                | "Pause when machine goes to sleep",
            ) => "Pause/resume when",
            (
                0,
                "Behavior",
                "Group media in playlist when opening multiple files at once"
                | "Allow opening the same file in multiple windows",
            ) => "Always open media in new window",
            (0, "Behavior", "Allow screen saver for audio playback") => "Prevent screen saver",
            (0, "Behavior", "Update check interval" | "Receive beta updates") => {
                "Check for updates automatically"
            }
            (0, "History", "Track all played files in \"Open Recent\" menu") => {
                "Enable \"Open Recent\" menu"
            }
            (0, "Playlist", "Only in Music Mode") => {
                "Show artist and track name for audio files when available"
            }
            (1, "On-Screen Controller", "Base remaining time on playback speed") => {
                "Show remaining time instead of total duration"
            }
            (
                1,
                "On-Screen Display",
                "Suppress file-start messages"
                | "Suppress pause and resume messages"
                | "Suppress seek messages"
                | "Suppress speed messages",
            ) => "Suppress messages for:",
            (
                1,
                "Thumbnail Preview",
                "Maximum cache size"
                | "Generate previews for files on remote volumes"
                | "Thumbnail width",
            ) => "Enable thumbnail preview",
            (1, "Picture-in-Picture", "Only for video files") => "Toggle by minimizing the window",
            (2, "Color and HDR", "Override target peak" | "Tone mapping algorithm") => {
                "Tone Mapping"
            }
            (2, "Color and HDR", "Override tone-mapping parameter") => "Tone mapping algorithm",
            (3, "Hardware", "AC-3" | "DTS" | "DTS-HD" | "E-AC-3" | "TrueHD") => "S/PDIF output",
            (3, "Volume", "ReplayGain preamp (dB)" | "Allow gain to clip") => "ReplayGain",
            (4, "Auto Load", "Priority keywords" | "Search paths") => "Advanced",
            (4, "Text Subtitles", "Blur" | "Font spacing") => "Other styles",
            (4, "Online Subtitles", "Assrt.net token" | "OpenSubtitles API key") => {
                "Subtitle provider"
            }
            (
                5,
                "Cache",
                "Buffer before starting playback"
                | "Seconds to buffer before restarting"
                | "Seconds to prefetch"
                | "Cache buffer size (KiB)",
            ) => "Prefetch and buffer network data",
            (5, "Online Videos (yt-dlp)", "Custom youtube-dl path" | "Raw options") => {
                "Enable mpv's youtube-dl script"
            }
            _ => return None,
        })
    }
}

struct Control {
    section: &'static str,
    title: &'static str,
    terms: &'static str,
    availability: Availability,
}

const fn control(section: &'static str, title: &'static str, terms: &'static str) -> Control {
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
