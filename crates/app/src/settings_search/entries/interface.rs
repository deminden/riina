use super::{Control, Section, control};

pub(super) const INTERFACE: &[Control] = &[
    control(Section::Appearance, "Appearance", "dark light system theme"),
    control(
        Section::Appearance,
        "Platform Materials",
        "liquid glass mica acrylic glass material translucency overlay controller sidebar",
    ),
    control(
        Section::Appearance,
        "Compact interface",
        "compact controls spacing",
    ),
    control(
        Section::Window,
        "Initial window size",
        "startup initial width height dimensions size points screen percent",
    ),
    control(
        Section::Window,
        "Initial window position",
        "startup initial position x y offset left right bottom top screen",
    ),
    control(
        Section::Window,
        "Resize window to",
        "resize fit screen video size half one 1.5x 2x always manually never",
    ),
    control(
        Section::Window,
        "Use physical resolution on Retina displays",
        "physical resolution retina pixels display scale",
    ),
    control(
        Section::Window,
        "Always float on top while playing",
        "stay above other windows floating window level",
    ),
    control(
        Section::Window,
        "Always show float on top status in the title bar",
        "always show pin icon topmost status title bar",
    ),
    control(
        Section::OnScreenController,
        "Floating, Top, Bottom",
        "osc position layout",
    ),
    control(
        Section::OnScreenController,
        "Dock control bar and titlebar",
        "dock controls",
    ),
    control(
        Section::OnScreenController,
        "Show chapter position in progress bar",
        "chapter timeline marker position progress bar",
    ),
    control(
        Section::OnScreenController,
        "Snap to center when dragging",
        "center align floating osc control bar",
    ),
    control(
        Section::OnScreenController,
        "Show remaining time instead of total duration",
        "time label countdown controller timeline",
    ),
    control(
        Section::OnScreenController,
        "Base remaining time on playback speed",
        "scale countdown controller timeline",
    ),
    control(
        Section::OnScreenController,
        "Use left/right button for",
        "osc transport arrow playback speed playlist navigation seek scrub 10 seconds",
    ),
    control(
        Section::OnScreenController,
        "Prevent scroll wheel from changing playback position",
        "disable seek slider scrolling mouse",
    ),
    control(
        Section::OnScreenController,
        "Prevent scroll wheel from changing volume",
        "disable volume slider scrolling mouse",
    ),
    control(
        Section::OnScreenController,
        "Toolbar buttons",
        "arrange reorder hide customization",
    ),
    control(
        Section::OnScreenDisplay,
        "Enable OSD",
        "overlay display messages",
    ),
    control(
        Section::OnScreenDisplay,
        "Suppress messages for:",
        "osd suppress messages",
    ),
    control(
        Section::OnScreenDisplay,
        "Suppress file-start messages",
        "overlay file start notification",
    ),
    control(
        Section::OnScreenDisplay,
        "Suppress pause and resume messages",
        "overlay pause resume playback",
    ),
    control(
        Section::OnScreenDisplay,
        "Suppress seek messages",
        "overlay seeking",
    ),
    control(
        Section::OnScreenDisplay,
        "Suppress speed messages",
        "overlay playback speed",
    ),
    control(
        Section::OnScreenController,
        "Auto hide after",
        "controls visibility fade inactivity duration",
    ),
    control(
        Section::OnScreenDisplay,
        "Auto hide after",
        "overlay timeout seconds duration",
    ),
    control(
        Section::OnScreenDisplay,
        "Text size",
        "overlay font point size",
    ),
    control(
        Section::OnScreenDisplay,
        "Time and battery in full screen",
        "fullscreen status time clock battery information",
    ),
    control(
        Section::PictureInPicture,
        "Window after entering",
        "pip do nothing hide minimize main player window",
    ),
    control(
        Section::PictureInPicture,
        "Automatically pause playback",
        "pip pause playback enter",
    ),
    control(
        Section::PictureInPicture,
        "Toggle by minimizing the window",
        "pip minimize unminimize toggle window",
    ),
    control(
        Section::PictureInPicture,
        "Only for video files",
        "pip minimize audio only video",
    ),
    control(
        Section::ThumbnailPreview,
        "Enable thumbnail preview",
        "timeline scrub hover",
    ),
    control(
        Section::ThumbnailPreview,
        "Maximum cache size",
        "thumbnail previews disk limit MB",
    ),
    control(
        Section::ThumbnailPreview,
        "Generate previews for files on remote volumes",
        "thumbnail network remote drives",
    ),
    control(
        Section::ThumbnailPreview,
        "Thumbnail width",
        "thumbnail preview dimensions size",
    ),
    control(
        Section::Accessibility,
        "Disable animations",
        "accessibility reduce motion animation vestibular",
    ),
];
