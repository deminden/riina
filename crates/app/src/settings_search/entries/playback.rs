use super::{Availability, Control, control};

pub(super) const VIDEO: &[Control] = &[
    control(
        "Decoding",
        "Number of threads",
        "video decoder lavc count concurrency automatic",
    ),
    control(
        "Decoding",
        "Hardware decoder",
        "disabled auto copy acceleration",
    ),
    control(
        "Decoding",
        "Force dedicated GPU",
        "discrete graphics high performance adapter d3d11",
    )
    .shown(Availability::DedicatedGpu),
    control(
        "Live Text",
        "Live Text",
        "recognize OCR selectable frame text accessibility",
    )
    .shown(Availability::LiveText),
    control(
        "Color and HDR",
        "Load ICC profile",
        "color management display profile SDR",
    )
    .shown(Availability::MacOnly),
    control(
        "Color and HDR",
        "Enable HDR mode",
        "enable high dynamic range by default",
    ),
    control(
        "Color and HDR",
        "Tone Mapping",
        "hdr map high dynamic range brightness",
    ),
    control(
        "Color and HDR",
        "Override target peak",
        "hdr tone mapping luminance brightness nits",
    ),
    control(
        "Color and HDR",
        "Tone mapping algorithm",
        "hdr tone mapping algorithm clip mobius reinhard hable bt2390 gamma linear",
    ),
    control(
        "Color and HDR",
        "Override tone-mapping parameter",
        "hdr tone mapping parameter tuning",
    ),
];

pub(super) const AUDIO: &[Control] = &[
    control(
        "Hardware",
        "Audio decoding threads",
        "audio decoder parallel decode automatic",
    ),
    control(
        "Hardware",
        "Audio driver",
        "audio threads and driver hardware backend wasapi coreaudio pipewire",
    ),
    control(
        "Hardware",
        "Preferred audio device",
        "audio output device speakers headphones",
    ),
    control(
        "Hardware",
        "S/PDIF output",
        "spdif digital passthrough codecs",
    ),
    control(
        "Hardware",
        "AC-3",
        "spdif passthrough ac3 dolby digital codec",
    ),
    control("Hardware", "DTS", "spdif passthrough digital audio codec"),
    control(
        "Hardware",
        "DTS-HD",
        "spdif passthrough dtshd high definition codec",
    ),
    control(
        "Hardware",
        "E-AC-3",
        "spdif passthrough eac3 dolby digital plus codec",
    ),
    control(
        "Hardware",
        "TrueHD",
        "spdif passthrough true hd dolby lossless codec",
    ),
    control("Volume", "Initial volume", "initial audio volume start"),
    control(
        "Volume",
        "ReplayGain",
        "gain adjustment replay gain track album off normalization",
    ),
    control(
        "Volume",
        "ReplayGain preamp (dB)",
        "replay gain preamplifier",
    ),
    control(
        "Volume",
        "Allow gain to clip",
        "replay gain distortion prevent clipping",
    ),
    control(
        "Volume",
        "ReplayGain fallback (dB)",
        "replay gain amplification without tags",
    ),
    control(
        "Volume",
        "Allow volume boost (up to 200%)",
        "amplify gain volume cap",
    ),
    control(
        "Other",
        "Gapless playback",
        "audio seamless disabled weak strong",
    ),
    control(
        "Other",
        "Preferred audio languages",
        "gapless playback and languages audio language alang",
    ),
];

pub(super) const SUBTITLES: &[Control] = &[
    control(
        "Auto Load",
        "Subtitle matching mode",
        "disabled filename intelligent auto load",
    ),
    control("Auto Load", "Advanced", "subtitle auto load"),
    control("Auto Load", "Priority keywords", "filename comma separated"),
    control("Auto Load", "Search paths", "directories subtitle folder"),
    control(
        "ASS Subtitles",
        "Override level",
        "primary secondary no yes scale force strip",
    ),
    control(
        "Text Subtitles",
        "Font and size",
        "choose bold italic typeface",
    ),
    control(
        "Text Subtitles",
        "Color",
        "subtitle text foreground palette opacity",
    ),
    control(
        "Text Subtitles",
        "Border Style",
        "outline and shadow opaque box background box",
    ),
    control("Text Subtitles", "Border", "outline size color"),
    control(
        "Text Subtitles",
        "Shadow",
        "subtitle offset shadow color background",
    ),
    control(
        "Text Subtitles",
        "Other styles",
        "subtitle advanced style effects",
    ),
    control("Text Subtitles", "Blur", "subtitle smooth soften edges"),
    control(
        "Text Subtitles",
        "Font spacing",
        "subtitle character spacing tracking",
    ),
    control("Position", "Align", "left center right top bottom x y"),
    control(
        "Position",
        "Margin",
        "subtitle margins horizontal vertical x y",
    ),
    control(
        "Position",
        "Vertical position",
        "vertical subtitle position percent",
    ),
    control(
        "Position",
        "Display subtitles in fullscreen letterboxes",
        "subtitle black bars letterbox",
    ),
    control(
        "Position",
        "Scale subtitles with window size",
        "subtitle resizing window scaling",
    ),
    control("Other", "Preferred language", "language codes"),
    control("Other", "Default encoding", "charset text"),
    control(
        "Online Subtitles",
        "Subtitle provider",
        "Assrt.net OpenSubtitles Shooter.cn source service local file hash API key token",
    ),
    control(
        "Online Subtitles",
        "Assrt.net token",
        "account API key credential",
    )
    .shown(Availability::SubtitleProvider(1)),
    control(
        "Online Subtitles",
        "OpenSubtitles API key",
        "online subtitle search download provider account key",
    )
    .shown(Availability::SubtitleProvider(0)),
    control(
        "Online Subtitles",
        "Automatic subtitle search",
        "online automatically duration threshold minutes",
    ),
];
