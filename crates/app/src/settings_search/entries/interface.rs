use super::{Control, control};

pub(super) const INTERFACE: &[Control] = &[
    control("Appearance", "Appearance", "dark light system theme"),
    control(
        "Appearance",
        "Platform Materials",
        "liquid glass mica acrylic glass material translucency overlay controller sidebar",
    ),
    control(
        "Appearance",
        "Compact interface",
        "compact controls spacing",
    ),
    control(
        "Window",
        "Initial window size",
        "startup initial width height dimensions size points screen percent",
    ),
    control(
        "Window",
        "Initial window position",
        "startup initial position x y offset left right bottom top screen",
    ),
    control(
        "Window",
        "Resize window to",
        "resize fit screen video size half one 1.5x 2x always manually never",
    ),
    control(
        "Window",
        "Use physical resolution on Retina displays",
        "physical resolution retina pixels display scale",
    ),
    control(
        "Window",
        "Always float on top while playing",
        "stay above other windows floating window level",
    ),
    control(
        "Window",
        "Always show float on top status in the title bar",
        "always show pin icon topmost status title bar",
    ),
    control(
        "On-Screen Controller",
        "Floating, Top, Bottom",
        "osc position layout",
    ),
    control(
        "On-Screen Controller",
        "Dock control bar and titlebar",
        "dock controls",
    ),
    control(
        "On-Screen Controller",
        "Show chapter position in progress bar",
        "chapter timeline marker position progress bar",
    ),
    control(
        "On-Screen Controller",
        "Snap to center when dragging",
        "center align floating osc control bar",
    ),
    control(
        "On-Screen Controller",
        "Show remaining time instead of total duration",
        "time label countdown controller timeline",
    ),
    control(
        "On-Screen Controller",
        "Base remaining time on playback speed",
        "scale countdown controller timeline",
    ),
    control(
        "On-Screen Controller",
        "Use left/right button for",
        "osc transport arrow playback speed playlist navigation seek scrub 10 seconds",
    ),
    control(
        "On-Screen Controller",
        "Prevent scroll wheel from changing playback position",
        "disable seek slider scrolling mouse",
    ),
    control(
        "On-Screen Controller",
        "Prevent scroll wheel from changing volume",
        "disable volume slider scrolling mouse",
    ),
    control(
        "On-Screen Controller",
        "Toolbar buttons",
        "arrange reorder hide customization",
    ),
    control(
        "On-Screen Display",
        "Enable OSD",
        "overlay display messages",
    ),
    control(
        "On-Screen Display",
        "Suppress messages for:",
        "osd suppress messages",
    ),
    control(
        "On-Screen Display",
        "Suppress file-start messages",
        "overlay file start notification",
    ),
    control(
        "On-Screen Display",
        "Suppress pause and resume messages",
        "overlay pause resume playback",
    ),
    control(
        "On-Screen Display",
        "Suppress seek messages",
        "overlay seeking",
    ),
    control(
        "On-Screen Display",
        "Suppress speed messages",
        "overlay playback speed",
    ),
    control(
        "On-Screen Controller",
        "Auto hide after",
        "controls visibility fade inactivity duration",
    ),
    control(
        "On-Screen Display",
        "Auto hide after",
        "overlay timeout seconds duration",
    ),
    control("On-Screen Display", "Text size", "overlay font point size"),
    control(
        "On-Screen Display",
        "Time and battery in full screen",
        "fullscreen status time clock battery information",
    ),
    control(
        "Picture-in-Picture",
        "Window after entering",
        "pip do nothing hide minimize main player window",
    ),
    control(
        "Picture-in-Picture",
        "Automatically pause playback",
        "pip pause playback enter",
    ),
    control(
        "Picture-in-Picture",
        "Toggle by minimizing the window",
        "pip minimize unminimize toggle window",
    ),
    control(
        "Picture-in-Picture",
        "Only for video files",
        "pip minimize audio only video",
    ),
    control(
        "Thumbnail Preview",
        "Enable thumbnail preview",
        "timeline scrub hover",
    ),
    control(
        "Thumbnail Preview",
        "Maximum cache size",
        "thumbnail previews disk limit MB",
    ),
    control(
        "Thumbnail Preview",
        "Generate previews for files on remote volumes",
        "thumbnail network remote drives",
    ),
    control(
        "Thumbnail Preview",
        "Thumbnail width",
        "thumbnail preview dimensions size",
    ),
    control(
        "Accessibility",
        "Disable animations",
        "accessibility reduce motion animation vestibular",
    ),
];
