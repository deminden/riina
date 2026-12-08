//! Open the Settings topic in the system browser without blocking the window.
use crate::{PreferencesWindow, background, platform};
use riina_ui::{PreferencesHelp, PreferencesHelpTopic};
use slint::ComponentHandle;

pub(super) fn connect(window: &PreferencesWindow) {
    let weak = window.as_weak();
    window.global::<PreferencesHelp>().on_open(move |topic| {
        let target = weak.clone();
        if let Err(error) = background::spawn_named("riina-preferences-help", move || {
            if let Err(error) = platform::open_http_url_in_browser(documentation(topic)) {
                // Fails only after the event loop has closed, when the update has no recipient.
                let _ = background::to_ui(target, move |window| report(&window, error));
            }
        }) && let Some(window) = weak.upgrade()
        {
            report(&window, error);
        }
    });
}

fn report(window: &PreferencesWindow, error: std::io::Error) {
    let message = window.global::<PreferencesHelp>().get_open_error();
    window.set_profile_status(format!("{message}. {error}").into());
}

fn documentation(topic: PreferencesHelpTopic) -> &'static str {
    use PreferencesHelpTopic::*;
    match topic {
        Animations => {
            "https://developer.apple.com/design/human-interface-guidelines/accessibility#Cognitive"
        }
        ToneMapping => "https://en.wikipedia.org/wiki/Tone_mapping",
        TargetPeak => "https://mpv.io/manual/stable/#options-target-peak",
        ToneMappingAlgorithm => "https://mpv.io/manual/stable/#options-tone-mapping",
        ToneMappingParameter => "https://mpv.io/manual/stable/#options-tone-mapping-param",
        AudioDriver if crate::platform::capabilities().core_audio => {
            "https://mpv.io/manual/stable/#audio-output-drivers-coreaudio"
        }
        AudioDriver => "https://mpv.io/manual/stable/#audio-output-drivers",
        AudioPassthrough => "https://mpv.io/manual/stable/#options-audio-spdif",
        ReplayGain => "https://mpv.io/manual/stable/#options-replaygain",
        GaplessAudio => "https://mpv.io/manual/stable/#options-gapless-audio",
        SubtitleOverrides => "https://mpv.io/manual/stable/#options-sub-ass-override",
        SubtitleBorderStyle => "https://mpv.io/manual/stable/#options-sub-border-style",
        OpenSubtitles => "https://opensubtitles.tawk.help/article/getting-started",
        Assrt => "https://secure.assrt.net/api/doc",
        CachePauseInitial => "https://mpv.io/manual/stable/#options-cache-pause-initial",
        CachePauseWait => "https://mpv.io/manual/stable/#options-cache-pause-wait",
        CachePrefetch => "https://mpv.io/manual/stable/#options-cache-secs",
        CacheSize => "https://mpv.io/manual/stable/#options-demuxer-max-bytes",
        OnlineVideos => "https://github.com/yt-dlp/yt-dlp#readme",
        KeyBindings => "https://github.com/iina/iina/wiki/Manage-Key-Bindings",
        MpvOptions => "https://github.com/iina/iina/wiki/MPV-Options-and-Properties",
    }
}
