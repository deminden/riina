use super::{Availability, Control, Section, control};

pub(super) const GENERAL: &[Control] = &[
    control(Section::Page, "General", "preferences"),
    control(
        Section::Behavior,
        "At launch",
        "startup welcome window open file panel nothing",
    ),
    control(
        Section::Behavior,
        "When media is opened",
        "pause fullscreen open",
    ),
    control(Section::Behavior, "Pause", "pause when opened"),
    control(Section::Behavior, "Enter fullscreen", "full screen"),
    control(
        Section::Behavior,
        "Automatically switch to Music Mode",
        "audio music mode auto open",
    ),
    control(
        Section::Behavior,
        "Show playlist in Music Mode",
        "audio music mode queue",
    ),
    control(
        Section::Behavior,
        "Show album artwork in Music Mode",
        "audio music mode cover art",
    ),
    control(
        Section::Behavior,
        "Pause/resume when",
        "playback pause policy",
    ),
    control(
        Section::Behavior,
        "Play when entering fullscreen",
        "resume full screen",
    ),
    control(
        Section::Behavior,
        "Pause when leaving fullscreen",
        "exit fullscreen",
    ),
    control(
        Section::Behavior,
        "Window becomes inactive/active",
        "pause window focus",
    )
    .shown(Availability::InactivePause),
    control(
        Section::Behavior,
        "Minimized/un-minimized",
        "pause minimize restore",
    ),
    control(
        Section::Behavior,
        "Pause when machine goes to sleep",
        "sleep suspend power",
    )
    .shown(Availability::SuspendPause),
    control(
        Section::Behavior,
        "Always open media in new window",
        "multiple player windows",
    ),
    control(
        Section::Behavior,
        "Group media in playlist when opening multiple files at once",
        "multiple open group",
    ),
    control(
        Section::Behavior,
        "Allow opening the same file in multiple windows",
        "duplicate players",
    ),
    control(
        Section::Behavior,
        "Quit after all windows are closed",
        "exit quit on last window",
    ),
    control(
        Section::Behavior,
        "Keep window open after playback finishes",
        "keep open at end of file",
    ),
    control(
        Section::Behavior,
        "Use legacy full screen",
        "fullscreen current space pre lion",
    )
    .shown(Availability::MacOnly),
    control(
        Section::Behavior,
        "Black out other monitors while in full screen",
        "fullscreen darken secondary displays",
    ),
    control(
        Section::Behavior,
        "Prevent screen saver",
        "prevent display sleep idle power during playback",
    ),
    control(
        Section::Behavior,
        "Allow screen saver for audio playback",
        "display sleep audio music mode idle power",
    ),
    control(
        Section::Behavior,
        "Check for updates automatically",
        "software update background interval hour day week month",
    ),
    control(
        Section::Behavior,
        "Update check interval",
        "check every software update schedule",
    ),
    control(
        Section::Behavior,
        "Receive beta updates",
        "software update prerelease preview release channel",
    ),
    control(
        Section::History,
        "Resume last position",
        "resume playback history",
    ),
    control(
        Section::History,
        "Record playback history",
        "save playback history",
    ),
    control(
        Section::History,
        "Enable \"Open Recent\" menu",
        "recent files documents",
    ),
    control(
        Section::History,
        "Track all played files in \"Open Recent\" menu",
        "all recent files documents",
    ),
    control(
        Section::Playlist,
        "Add files in the same folder automatically",
        "playlist autoload folder",
    ),
    control(
        Section::Playlist,
        "Play next item automatically",
        "playlist advance",
    ),
    control(
        Section::Playlist,
        "Show artist and track name for audio files when available",
        "playlist artist title metadata audio tags music",
    ),
    control(
        Section::Playlist,
        "Only in Music Mode",
        "playlist audio metadata artist track title music mode only",
    ),
    control(
        Section::Playlist,
        "Loop when a file is opened manually",
        "repeat file playlist",
    ),
    control(
        Section::Screenshots,
        "Save to",
        "screenshot folder destination path",
    ),
    control(
        Section::Screenshots,
        "Format",
        "screenshot avif jpeg jpg jpeg xl jxl png webp",
    ),
    control(Section::Screenshots, "Copy to clipboard", "screenshot copy"),
    control(
        Section::Screenshots,
        "Include subtitles",
        "subtitle captions screenshot",
    ),
    control(
        Section::Screenshots,
        "Show previews after taking screenshots",
        "preview screenshot",
    ),
];
