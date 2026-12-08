//! Own the WinRT event tokens for the current transport registration.
use super::actions::{Action, Destination};
use ::windows::{
    Foundation::TypedEventHandler,
    Media::{
        AutoRepeatModeChangeRequestedEventArgs, MediaPlaybackAutoRepeatMode,
        PlaybackPositionChangeRequestedEventArgs, PlaybackRateChangeRequestedEventArgs,
        SystemMediaTransportControls as Controls,
        SystemMediaTransportControlsButtonPressedEventArgs,
    },
};
use riina_core::LoopMode;

pub(super) struct Events {
    controls: Controls,
    button: Option<i64>,
    position: Option<i64>,
    rate: Option<i64>,
    repeat: Option<i64>,
}

impl Events {
    pub(super) fn open(
        controls: &Controls,
        destination: Destination,
    ) -> ::windows::core::Result<Self> {
        let mut events = Self {
            controls: controls.clone(),
            button: None,
            position: None,
            rate: None,
            repeat: None,
        };
        let button = destination.clone();
        events.button = Some(controls.ButtonPressed(&TypedEventHandler::<
            Controls,
            SystemMediaTransportControlsButtonPressedEventArgs,
        >::new(move |_, event| {
            if let Some(event) = event.as_ref() {
                button.post(Action::Button(event.Button()?));
            }
            Ok(())
        }))?);
        let position = destination.clone();
        events.position = Some(
            controls.PlaybackPositionChangeRequested(&TypedEventHandler::<
                Controls,
                PlaybackPositionChangeRequestedEventArgs,
            >::new(move |_, event| {
                if let Some(event) = event.as_ref() {
                    let ticks = event.RequestedPlaybackPosition()?.Duration;
                    if ticks >= 0 {
                        position.post(Action::Position(ticks as f64 / 10_000_000.0));
                    }
                }
                Ok(())
            }))?,
        );
        let rate = destination.clone();
        events.rate =
            Some(controls.PlaybackRateChangeRequested(&TypedEventHandler::<
                Controls,
                PlaybackRateChangeRequestedEventArgs,
            >::new(move |_, event| {
                if let Some(event) = event.as_ref() {
                    rate.post(Action::Rate(event.RequestedPlaybackRate()?));
                }
                Ok(())
            }))?);
        events.repeat = Some(controls.AutoRepeatModeChangeRequested(&TypedEventHandler::<
            Controls,
            AutoRepeatModeChangeRequestedEventArgs,
        >::new(
            move |_, event| {
                if let Some(event) = event.as_ref()
                    && let Some(mode) = requested_repeat_mode(event.RequestedAutoRepeatMode()?)
                {
                    destination.post(Action::Repeat(mode));
                }
                Ok(())
            },
        ))?);
        Ok(events)
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        if let Some(token) = self.repeat.take() {
            // Best-effort during teardown; the object is released next either way.
            let _ = self.controls.RemoveAutoRepeatModeChangeRequested(token);
        }
        if let Some(token) = self.rate.take() {
            // Best-effort during teardown; the object is released next either way.
            let _ = self.controls.RemovePlaybackRateChangeRequested(token);
        }
        if let Some(token) = self.position.take() {
            // Best-effort during teardown; the object is released next either way.
            let _ = self.controls.RemovePlaybackPositionChangeRequested(token);
        }
        if let Some(token) = self.button.take() {
            // Best-effort during teardown; the object is released next either way.
            let _ = self.controls.RemoveButtonPressed(token);
        }
    }
}

fn requested_repeat_mode(mode: MediaPlaybackAutoRepeatMode) -> Option<LoopMode> {
    match mode {
        MediaPlaybackAutoRepeatMode::None => Some(LoopMode::Off),
        MediaPlaybackAutoRepeatMode::Track => Some(LoopMode::File),
        MediaPlaybackAutoRepeatMode::List => Some(LoopMode::Playlist),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_requests_select_the_native_mode_and_ignore_unknown_values() {
        assert_eq!(
            requested_repeat_mode(MediaPlaybackAutoRepeatMode::None),
            Some(LoopMode::Off)
        );
        assert_eq!(
            requested_repeat_mode(MediaPlaybackAutoRepeatMode::Track),
            Some(LoopMode::File)
        );
        assert_eq!(
            requested_repeat_mode(MediaPlaybackAutoRepeatMode::List),
            Some(LoopMode::Playlist)
        );
        assert_eq!(
            requested_repeat_mode(MediaPlaybackAutoRepeatMode(i32::MAX)),
            None
        );
    }
}
