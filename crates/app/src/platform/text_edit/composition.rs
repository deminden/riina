//! Deliver text replacements through Slint's input and history path.

use i_slint_core::input::{InternalKeyEvent, KeyEvent, KeyEventType};
use slint::{
    SharedString, Window,
    platform::{WindowEvent, WindowEventDispatchResult},
};
use std::ops::Range;

pub(in crate::platform) fn commit_text(
    window: &Window,
    text: impl Into<SharedString>,
    replacement_range: Option<Range<i32>>,
) -> bool {
    let mut key_event = KeyEvent::default();
    key_event.text = text.into();
    let event = WindowEvent::internal(InternalKeyEvent {
        event_type: KeyEventType::CommitComposition,
        key_event,
        replacement_range,
        ..Default::default()
    });
    matches!(
        window.dispatch_event_with_result(event),
        Ok(WindowEventDispatchResult::Accepted)
    )
}
