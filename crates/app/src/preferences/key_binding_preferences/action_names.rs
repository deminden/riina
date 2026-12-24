//! Put the commands of a key binding set into words.
use crate::PreferencesWindow;
use riina_ui::{KeyAction, KeyActionText};
use slint::{ComponentHandle, SharedString};

/// What the listed actions are called; a command without a name shows as it is.
pub(super) trait ActionNames {
    fn name(&self, action: KeyAction, amount: &str) -> SharedString;

    fn describe(&self, command: &str) -> SharedString {
        parse(command).map_or_else(
            || command.into(),
            |(action, amount)| self.name(action, &amount),
        )
    }
}

impl ActionNames for PreferencesWindow {
    fn name(&self, action: KeyAction, amount: &str) -> SharedString {
        self.global::<KeyActionText>()
            .invoke_describe(action, amount.into())
    }
}

pub(super) fn parse(command: &str) -> Option<(KeyAction, String)> {
    let words: Vec<_> = command.split_whitespace().collect();
    // Whether mpv shows its own message, or seeks precisely, leaves the action the same.
    let words = words.strip_prefix(&["no-osd"]).unwrap_or(&words);
    let words = match words {
        ["seek", _, "exact"] => &words[..2],
        words => words,
    };
    match words {
        [command] => named(command),
        ["cycle", property]
        | [
            "cycle",
            property @ ("audio" | "sub" | "video"),
            "up" | "down",
        ] => cycled(property),
        ["cycle-values", "loop" | "loop-file", ..] => Some(KeyAction::LoopFile),
        ["set", "pause", "yes"] => Some(KeyAction::Pause),
        ["set", "pause", "no"] => Some(KeyAction::Play),
        ["set", "fullscreen", "yes"] => Some(KeyAction::EnterFullScreen),
        ["set", "fullscreen", "no"] => Some(KeyAction::ExitFullScreen),
        [verb, subject, amount] => return measured(verb, subject, amount),
        [verb @ ("seek" | "sub-seek"), amount] => return moved(verb, amount),
        _ => None,
    }
    .map(|action| (action, String::new()))
}

fn named(command: &str) -> Option<KeyAction> {
    Some(match command {
        "stop" => KeyAction::Stop,
        "quit" => KeyAction::Quit,
        "frame-step" => KeyAction::NextFrame,
        "frame-back-step" => KeyAction::PreviousFrame,
        "playlist-next" => KeyAction::NextItem,
        "playlist-shuffle" => KeyAction::ShufflePlaylist,
        "playlist-prev" => KeyAction::PreviousItem,
        "ab-loop" => KeyAction::LoopRange,
        "show-progress" => KeyAction::ShowProgress,
        "screenshot" => KeyAction::Screenshot,
        "video-panel" => KeyAction::VideoPanel,
        "audio-panel" => KeyAction::AudioPanel,
        "sub-panel" => KeyAction::SubtitlePanel,
        "playlist-panel" => KeyAction::PlaylistPanel,
        "chapter-panel" => KeyAction::ChapterPanel,
        "bigger-window" => KeyAction::LargerWindow,
        "smaller-window" => KeyAction::SmallerWindow,
        "fit-to-screen" => KeyAction::FitWindow,
        "toggle-pip" => KeyAction::TogglePip,
        "toggle-music-mode" => KeyAction::ToggleMusicMode,
        "toggle-flip" => KeyAction::Flip,
        "toggle-mirror" => KeyAction::Mirror,
        "live-text" => KeyAction::LiveText,
        "find-online-subs" => KeyAction::FindOnlineSubtitles,
        "save-downloaded-sub" => KeyAction::SaveDownloadedSubtitle,
        "open-file" => KeyAction::OpenFile,
        "open-url" => KeyAction::OpenUrl,
        "save-playlist" => KeyAction::SavePlaylist,
        "show-current-file-in-finder" => KeyAction::ShowInFileManager,
        "delete-current-file" if crate::platform::system_trash_name() == "Recycle Bin" => {
            KeyAction::MoveToRecycleBin
        }
        "delete-current-file" => KeyAction::MoveToTrash,
        "delete-current-file-hard" => KeyAction::DeletePermanently,
        _ => return None,
    })
}

fn cycled(property: &str) -> Option<KeyAction> {
    Some(match property {
        "pause" => KeyAction::PlayPause,
        "mute" => KeyAction::ToggleMute,
        "fullscreen" => KeyAction::ToggleFullScreen,
        "ontop" => KeyAction::ToggleOnTop,
        "sub-visibility" => KeyAction::ToggleSubtitles,
        "secondary-sub-visibility" => KeyAction::ToggleSecondSubtitles,
        "video" => KeyAction::CycleVideoTrack,
        "audio" => KeyAction::CycleAudioTrack,
        "sub" => KeyAction::CycleSubtitleTrack,
        "deinterlace" => KeyAction::ToggleDeinterlacing,
        "edition" => KeyAction::CycleEdition,
        _ => return None,
    })
}

fn moved(verb: &str, amount: &str) -> Option<(KeyAction, String)> {
    let steps: f64 = amount.parse().ok().filter(|steps| *steps != 0.0)?;
    let size = steps.abs();
    if verb == "sub-seek" {
        return (size == 1.0).then(|| {
            let action = if steps > 0.0 {
                KeyAction::NextSubtitleLine
            } else {
                KeyAction::PreviousSubtitleLine
            };
            (action, String::new())
        });
    }
    let minutes = size / 60.0;
    let whole_minutes = minutes >= 1.0 && minutes.fract() == 0.0;
    let action = match (steps > 0.0, whole_minutes) {
        (true, false) => KeyAction::SeekForward,
        (false, false) => KeyAction::SeekBackward,
        (true, true) => KeyAction::SeekForwardMinutes,
        (false, true) => KeyAction::SeekBackwardMinutes,
    };
    let shown = if whole_minutes { minutes } else { size };
    Some((action, shown.to_string()))
}

fn measured(verb: &str, subject: &str, amount: &str) -> Option<(KeyAction, String)> {
    if (verb, subject) == ("multiply", "speed") {
        return Some((KeyAction::MultiplySpeed, amount.to_owned()));
    }
    let value: f64 = amount.parse().ok()?;
    let size = value.abs().to_string();
    let (up, down, amount) = match (verb, subject) {
        ("set", "speed") => return Some((KeyAction::SetSpeed, size)),
        ("set", "window-scale") => return Some((KeyAction::WindowScale, size)),
        ("set", "audio-delay") if value == 0.0 => {
            return Some((KeyAction::ResetAudioDelay, String::new()));
        }
        ("set", "sub-delay") if value == 0.0 => {
            return Some((KeyAction::ResetSubtitleDelay, String::new()));
        }
        ("add", _) if value == 0.0 => return None,
        ("add", "volume") => (KeyAction::VolumeUp, KeyAction::VolumeDown, size),
        ("add", "audio-delay") => (KeyAction::AudioLater, KeyAction::AudioEarlier, size),
        ("add", "sub-delay") => (KeyAction::SubtitlesLater, KeyAction::SubtitlesEarlier, size),
        ("add", "sub-pos") => (KeyAction::SubtitlesDown, KeyAction::SubtitlesUp, size),
        ("add", "sub-scale") => (
            KeyAction::SubtitlesLarger,
            KeyAction::SubtitlesSmaller,
            size,
        ),
        ("add", "chapter") if value.abs() == 1.0 => {
            (KeyAction::NextChapter, KeyAction::PreviousChapter, size)
        }
        _ => return None,
    };
    Some((if value > 0.0 { up } else { down }, amount))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::key_binding_preferences::builtins::{
        BUILTIN_PROFILES, builtin_mappings,
    };

    #[test]
    fn every_default_binding_has_a_name() {
        let unnamed: Vec<_> = builtin_mappings(BUILTIN_PROFILES[0])
            .into_iter()
            .filter(|mapping| parse(&mapping.action).is_none())
            .map(|mapping| mapping.action)
            .collect();
        assert_eq!(unnamed, Vec::<String>::new());
    }

    #[test]
    fn amounts_keep_their_direction_and_unit() {
        for (command, action, amount) in [
            ("seek 5", KeyAction::SeekForward, "5"),
            ("seek -0.5", KeyAction::SeekBackward, "0.5"),
            ("seek -600", KeyAction::SeekBackwardMinutes, "10"),
            ("no-osd seek 1 exact", KeyAction::SeekForward, "1"),
            ("seek 90", KeyAction::SeekForward, "90"),
            ("add volume -1", KeyAction::VolumeDown, "1"),
            ("add sub-pos +1", KeyAction::SubtitlesDown, "1"),
            ("add sub-delay -0.1", KeyAction::SubtitlesEarlier, "0.1"),
            ("multiply speed 1/1.1", KeyAction::MultiplySpeed, "1/1.1"),
            ("set speed 1.0", KeyAction::SetSpeed, "1"),
        ] {
            assert_eq!(
                parse(command),
                Some((action, amount.to_owned())),
                "{command}"
            );
        }
        for command in [
            "seek 50 absolute-percent",
            "add volume loud",
            "seek 0",
            "run notepad",
            "",
        ] {
            assert_eq!(parse(command), None, "{command}");
        }
    }
}
