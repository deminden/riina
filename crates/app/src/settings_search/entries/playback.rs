use super::{Availability, Control, Section, control};

pub(super) const VIDEO: &[Control] = &[
    control(
        Section::Decoding,
        "Number of threads",
        "video decoder lavc count concurrency automatic",
    ),
    control(
        Section::Decoding,
        "Hardware decoder",
        "disabled auto copy acceleration",
    ),
    control(
        Section::Decoding,
        "Force dedicated GPU",
        "discrete graphics high performance adapter d3d11",
    )
    .shown(Availability::DedicatedGpu),
    control(
        Section::LiveText,
        "Live Text",
        "recognize OCR selectable frame text accessibility",
    )
    .shown(Availability::LiveText),
    control(
        Section::ColorAndHdr,
        "Load ICC profile",
        "color management display profile SDR",
    )
    .shown(Availability::MacOnly),
    control(
        Section::ColorAndHdr,
        "Enable HDR mode",
        "enable high dynamic range by default",
    ),
    control(
        Section::ColorAndHdr,
        "Tone Mapping",
        "hdr map high dynamic range brightness",
    ),
    control(
        Section::ColorAndHdr,
        "Override target peak",
        "hdr tone mapping luminance brightness nits",
    ),
    control(
        Section::ColorAndHdr,
        "Tone mapping algorithm",
        "hdr tone mapping algorithm clip mobius reinhard hable bt2390 gamma linear",
    ),
    control(
        Section::ColorAndHdr,
        "Override tone-mapping parameter",
        "hdr tone mapping parameter tuning",
    ),
];

pub(super) const AUDIO: &[Control] = &[
    control(
        Section::Hardware,
        "Audio decoding threads",
        "audio decoder parallel decode automatic",
    ),
    control(
        Section::Hardware,
        "Audio driver",
        "audio threads and driver hardware backend wasapi coreaudio pipewire",
    ),
    control(
        Section::Hardware,
        "Preferred audio device",
        "audio output device speakers headphones",
    ),
    control(
        Section::Hardware,
        "S/PDIF output",
        "spdif digital passthrough codecs",
    ),
    control(
        Section::Hardware,
        "AC-3",
        "spdif passthrough ac3 dolby digital codec",
    ),
    control(
        Section::Hardware,
        "DTS",
        "spdif passthrough digital audio codec",
    ),
    control(
        Section::Hardware,
        "DTS-HD",
        "spdif passthrough dtshd high definition codec",
    ),
    control(
        Section::Hardware,
        "E-AC-3",
        "spdif passthrough eac3 dolby digital plus codec",
    ),
    control(
        Section::Hardware,
        "TrueHD",
        "spdif passthrough true hd dolby lossless codec",
    ),
    control(
        Section::Volume,
        "Initial volume",
        "initial audio volume start",
    ),
    control(
        Section::Volume,
        "ReplayGain",
        "gain adjustment replay gain track album off normalization",
    ),
    control(
        Section::Volume,
        "ReplayGain preamp (dB)",
        "replay gain preamplifier",
    ),
    control(
        Section::Volume,
        "Allow gain to clip",
        "replay gain distortion prevent clipping",
    ),
    control(
        Section::Volume,
        "ReplayGain fallback (dB)",
        "replay gain amplification without tags",
    ),
    control(
        Section::Volume,
        "Allow volume boost (up to 200%)",
        "amplify gain volume cap",
    ),
    control(
        Section::Other,
        "Gapless playback",
        "audio seamless disabled weak strong",
    ),
    control(
        Section::Other,
        "Preferred audio languages",
        "gapless playback and languages audio language alang",
    ),
];

pub(super) const SUBTITLES: &[Control] = &[
    control(
        Section::AutoLoad,
        "Subtitle matching mode",
        "disabled filename intelligent auto load",
    ),
    control(Section::AutoLoad, "Advanced", "subtitle auto load"),
    control(
        Section::AutoLoad,
        "Priority keywords",
        "filename comma separated",
    ),
    control(
        Section::AutoLoad,
        "Search paths",
        "directories subtitle folder",
    ),
    control(
        Section::AssSubtitles,
        "Override level",
        "primary secondary no yes scale force strip",
    ),
    control(
        Section::TextSubtitles,
        "Font and size",
        "choose bold italic typeface",
    ),
    control(
        Section::TextSubtitles,
        "Color",
        "subtitle text foreground palette opacity",
    ),
    control(
        Section::TextSubtitles,
        "Border Style",
        "outline and shadow opaque box background box",
    ),
    control(Section::TextSubtitles, "Border", "outline size color"),
    control(
        Section::TextSubtitles,
        "Shadow",
        "subtitle offset shadow color background",
    ),
    control(
        Section::TextSubtitles,
        "Other styles",
        "subtitle advanced style effects",
    ),
    control(
        Section::TextSubtitles,
        "Blur",
        "subtitle smooth soften edges",
    ),
    control(
        Section::TextSubtitles,
        "Font spacing",
        "subtitle character spacing tracking",
    ),
    control(
        Section::Position,
        "Align",
        "left center right top bottom x y",
    ),
    control(
        Section::Position,
        "Margin",
        "subtitle margins horizontal vertical x y",
    ),
    control(
        Section::Position,
        "Vertical position",
        "vertical subtitle position percent",
    ),
    control(
        Section::Position,
        "Display subtitles in fullscreen letterboxes",
        "subtitle black bars letterbox",
    ),
    control(
        Section::Position,
        "Scale subtitles with window size",
        "subtitle resizing window scaling",
    ),
    control(Section::Other, "Preferred language", "language codes"),
    control(Section::Other, "Default encoding", "charset text"),
    control(
        Section::OnlineSubtitles,
        "Subtitle provider",
        "Assrt.net OpenSubtitles Shooter.cn source service local file hash API key token",
    ),
    control(
        Section::OnlineSubtitles,
        "Assrt.net token",
        "account API key credential",
    )
    .shown(Availability::SubtitleProvider(1)),
    control(
        Section::OnlineSubtitles,
        "OpenSubtitles API key",
        "online subtitle search download provider account key",
    )
    .shown(Availability::SubtitleProvider(0)),
    control(
        Section::OnlineSubtitles,
        "Automatic subtitle search",
        "online automatically duration threshold minutes",
    ),
];
