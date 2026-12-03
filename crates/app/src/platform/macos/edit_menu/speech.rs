//! Own the system synthesizer used for speech from Riina text fields.

use crate::platform::text_edit::Editor;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_avf_audio::{AVSpeechBoundary, AVSpeechSynthesizer, AVSpeechUtterance};
use objc2_foundation::NSString;
use std::cell::OnceCell;

thread_local! {
    static SYNTHESIZER: OnceCell<Retained<AVSpeechSynthesizer>> = const { OnceCell::new() };
}

pub(super) fn start(_main: MainThreadMarker, editor: &Editor, apply: bool) -> bool {
    let Some(text) = editor.text_for_speech() else {
        return false;
    };
    if apply {
        SYNTHESIZER.with(|slot| {
            // SAFETY: AppKit Edit actions confine this synthesizer to the main thread.
            unsafe {
                let synthesizer = slot.get_or_init(|| AVSpeechSynthesizer::new());
                synthesizer.stopSpeakingAtBoundary(AVSpeechBoundary::Immediate);
                let utterance =
                    AVSpeechUtterance::speechUtteranceWithString(&NSString::from_str(&text));
                synthesizer.speakUtterance(&utterance);
            }
        });
    }
    true
}

pub(super) fn stop(_main: MainThreadMarker, apply: bool) -> bool {
    SYNTHESIZER.with(|slot| {
        slot.get().is_some_and(|synthesizer| {
            // SAFETY: this is the same main thread that created and uses the synthesizer.
            unsafe {
                synthesizer.isSpeaking()
                    && (!apply || synthesizer.stopSpeakingAtBoundary(AVSpeechBoundary::Immediate))
            }
        })
    })
}
