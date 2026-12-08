use super::{Availability, Control, control};

pub(super) const GENERAL: &[Control] = &[
    control("", "General", "preferences"),
    control(
        "Behavior",
        "At launch",
        "startup welcome window open file panel nothing",
    ),
    control("Behavior", "When media is opened", "pause fullscreen open"),
    control("Behavior", "Pause", "pause when opened"),
    control("Behavior", "Enter fullscreen", "full screen"),
    control(
        "Behavior",
        "Automatically switch to Music Mode",
        "audio music mode auto open",
    ),
    control(
        "Behavior",
        "Show playlist in Music Mode",
        "audio music mode queue",
    ),
    control(
        "Behavior",
        "Show album artwork in Music Mode",
        "audio music mode cover art",
    ),
    control("Behavior", "Pause/resume when", "playback pause policy"),
    control(
        "Behavior",
        "Play when entering fullscreen",
        "resume full screen",
    ),
    control(
        "Behavior",
        "Pause when leaving fullscreen",
        "exit fullscreen",
    ),
    control(
        "Behavior",
        "Window becomes inactive/active",
        "pause window focus",
    )
    .shown(Availability::InactivePause),
    control(
        "Behavior",
        "Minimized/un-minimized",
        "pause minimize restore",
    ),
    control(
        "Behavior",
        "Pause when machine goes to sleep",
        "sleep suspend power",
    )
    .shown(Availability::SuspendPause),
    control(
        "Behavior",
        "Always open media in new window",
        "multiple player windows",
    ),
    control(
        "Behavior",
        "Group media in playlist when opening multiple files at once",
        "multiple open group",
    ),
    control(
        "Behavior",
        "Allow opening the same file in multiple windows",
        "duplicate players",
    ),
    control(
        "Behavior",
        "Quit after all windows are closed",
        "exit quit on last window",
    ),
    control(
        "Behavior",
        "Keep window open after playback finishes",
        "keep open at end of file",
    ),
    control(
        "Behavior",
        "Use legacy full screen",
        "fullscreen current space pre lion",
    )
    .shown(Availability::MacOnly),
    control(
        "Behavior",
        "Black out other monitors while in full screen",
        "fullscreen darken secondary displays",
    ),
    control(
        "Behavior",
        "Prevent screen saver",
        "prevent display sleep idle power during playback",
    ),
    control(
        "Behavior",
        "Allow screen saver for audio playback",
        "display sleep audio music mode idle power",
    ),
    control(
        "Behavior",
        "Check for updates automatically",
        "software update background interval hour day week month",
    ),
    control(
        "Behavior",
        "Update check interval",
        "check every software update schedule",
    ),
    control(
        "Behavior",
        "Receive beta updates",
        "software update prerelease preview release channel",
    ),
    control("History", "Resume last position", "resume playback history"),
    control(
        "History",
        "Record playback history",
        "save playback history",
    ),
    control(
        "History",
        "Enable \"Open Recent\" menu",
        "recent files documents",
    ),
    control(
        "History",
        "Track all played files in \"Open Recent\" menu",
        "all recent files documents",
    ),
    control(
        "Playlist",
        "Add files in the same folder automatically",
        "playlist autoload folder",
    ),
    control(
        "Playlist",
        "Play next item automatically",
        "playlist advance",
    ),
    control(
        "Playlist",
        "Show artist and track name for audio files when available",
        "playlist artist title metadata audio tags music",
    ),
    control(
        "Playlist",
        "Only in Music Mode",
        "playlist audio metadata artist track title music mode only",
    ),
    control(
        "Playlist",
        "Loop when a file is opened manually",
        "repeat file playlist",
    ),
    control(
        "Screenshots",
        "Save to",
        "screenshot folder destination path",
    ),
    control(
        "Screenshots",
        "Format",
        "screenshot avif jpeg jpg jpeg xl jxl png webp",
    ),
    control("Screenshots", "Copy to clipboard", "screenshot copy"),
    control(
        "Screenshots",
        "Include subtitles",
        "subtitle captions screenshot",
    ),
    control(
        "Screenshots",
        "Show previews after taking screenshots",
        "preview screenshot",
    ),
];
