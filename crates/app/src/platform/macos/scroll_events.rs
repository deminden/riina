use crate::{PlayerWindow, platform::player_input::NativeScrollEvent};
use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventPhase};
use slint::{ComponentHandle, winit_030::winit::event::TouchPhase};
use std::ptr::NonNull;

pub(crate) struct MacScrollEventMonitor {
    token: Retained<AnyObject>,
    _handler: RcBlock<dyn Fn(NonNull<NSEvent>) -> *mut NSEvent>,
}

impl MacScrollEventMonitor {
    pub(crate) fn new(
        app: &PlayerWindow,
        callback: impl Fn(NativeScrollEvent) + 'static,
    ) -> Result<Self, String> {
        let Some(mtm) = MainThreadMarker::new() else {
            return Err("macOS scroll monitoring must be installed on the main thread".into());
        };
        let app = app.as_weak();
        let handler: RcBlock<dyn Fn(NonNull<NSEvent>) -> *mut NSEvent> =
            RcBlock::new(move |event: NonNull<NSEvent>| {
                // SAFETY: AppKit passes a live scroll event for the duration of this
                // local-monitor callback. It is returned unchanged to normal dispatch.
                let event_ref = unsafe { event.as_ref() };
                let Some(owner) = app
                    .upgrade()
                    .and_then(|app| super::fullscreen::native_window(app.window()))
                else {
                    return event.as_ptr();
                };
                if event_ref
                    .window(mtm)
                    .as_ref()
                    .is_none_or(|window| Retained::as_ptr(window) != Retained::as_ptr(&owner))
                {
                    return event.as_ptr();
                }
                let phase = event_ref.phase();
                let momentum_phase = event_ref.momentumPhase();
                callback(NativeScrollEvent {
                    delta_x: event_ref.scrollingDeltaX(),
                    delta_y: event_ref.scrollingDeltaY(),
                    precise: event_ref.hasPreciseScrollingDeltas(),
                    natural_direction: event_ref.isDirectionInvertedFromDevice(),
                    phase_empty: phase.is_empty(),
                    phase_began: phase.contains(NSEventPhase::Began),
                    phase_ended: phase.intersects(NSEventPhase::Ended | NSEventPhase::Cancelled),
                    phase_cancelled: phase.contains(NSEventPhase::Cancelled),
                    momentum_phase_empty: momentum_phase.is_empty(),
                    winit_phase: winit_phase(phase, momentum_phase),
                });
                event.as_ptr()
            });
        // SAFETY: AppKit calls this monitor synchronously on the main thread. Its
        // block is retained with the returned token and returns the original event.
        let token = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                NSEventMask::ScrollWheel,
                &handler,
            )
        }
        .ok_or_else(|| "Could not install the native macOS scroll monitor".to_owned())?;
        Ok(Self {
            token,
            _handler: handler,
        })
    }
}

fn winit_phase(phase: NSEventPhase, momentum: NSEventPhase) -> TouchPhase {
    // Match Winit's public phase so queued metadata can be paired with its event.
    let convert = |phase| match phase {
        NSEventPhase::MayBegin | NSEventPhase::Began => Some(TouchPhase::Started),
        NSEventPhase::Ended | NSEventPhase::Cancelled => Some(TouchPhase::Ended),
        _ => None,
    };
    convert(momentum)
        .or_else(|| convert(phase))
        .unwrap_or(TouchPhase::Moved)
}

impl Drop for MacScrollEventMonitor {
    fn drop(&mut self) {
        // SAFETY: this token came from NSEvent's local-monitor registration and is
        // removed on the main thread when the owning player window is torn down.
        unsafe { NSEvent::removeMonitor(&self.token) };
    }
}
