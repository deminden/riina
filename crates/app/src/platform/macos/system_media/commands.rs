//! Own the MediaPlayer command targets and identify events from each installation.
use super::{MediaEvent, RemoteMediaAction, RemoteQueue};
use crate::platform::system_media_session::{key_actions::Transport, remote_profile::Intervals};
use block2::RcBlock;
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_foundation::{NSArray, NSNumber};
use objc2_media_player::{
    MPChangePlaybackPositionCommandEvent, MPChangePlaybackRateCommandEvent,
    MPChangeRepeatModeCommandEvent, MPRemoteCommand, MPRemoteCommandCenter, MPRemoteCommandEvent,
    MPRemoteCommandHandlerStatus, MPSkipIntervalCommand, MPSkipIntervalCommandEvent,
};
use std::{ptr::NonNull, sync::Arc};

type HandlerBlock = dyn Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus;

struct RegisteredTarget {
    command: Retained<MPRemoteCommand>,
    target: Retained<AnyObject>,
}

#[derive(Clone)]
struct Dispatch {
    queue: RemoteQueue,
    registration: Arc<()>,
}

impl Dispatch {
    fn enqueue(&self, action: RemoteMediaAction) -> MPRemoteCommandHandlerStatus {
        let Some(target) = self.queue.current_target() else {
            return MPRemoteCommandHandlerStatus::NoActionableNowPlayingItem;
        };
        let event = MediaEvent::Remote {
            target,
            action,
            registration: self.registration.clone(),
        };
        if self.queue.send(event) {
            MPRemoteCommandHandlerStatus::Success
        } else {
            MPRemoteCommandHandlerStatus::CommandFailed
        }
    }
}

pub(super) struct Commands {
    registration: Arc<()>,
    targets: Vec<RegisteredTarget>,
}

impl Commands {
    pub(super) fn accepts(&self, registration: &Arc<()>) -> bool {
        Arc::ptr_eq(&self.registration, registration)
    }

    pub(super) fn install(
        center: &MPRemoteCommandCenter,
        queue: RemoteQueue,
        intervals: Intervals,
    ) -> Self {
        let registration = Arc::new(());
        let sender = Dispatch {
            queue,
            registration: registration.clone(),
        };
        let mut commands = Self {
            registration,
            targets: Vec::new(),
        };
        // SAFETY: MPRemoteCommandCenter objects are accessed only from the
        // main UI thread; the handler blocks enqueue owned actions and never
        // call into AppKit from MediaPlayer's callback.
        unsafe {
            commands.add_simple(
                center.playCommand(),
                RemoteMediaAction::Transport(Transport::Play),
                sender.clone(),
            );
            commands.add_simple(
                center.pauseCommand(),
                RemoteMediaAction::Transport(Transport::Pause),
                sender.clone(),
            );
            commands.add_simple(
                center.togglePlayPauseCommand(),
                RemoteMediaAction::Transport(Transport::Toggle),
                sender.clone(),
            );
            commands.add_simple(
                center.stopCommand(),
                RemoteMediaAction::Transport(Transport::Stop),
                sender.clone(),
            );
            commands.add_simple(
                center.nextTrackCommand(),
                RemoteMediaAction::Next,
                sender.clone(),
            );
            commands.add_simple(
                center.previousTrackCommand(),
                RemoteMediaAction::Previous,
                sender.clone(),
            );
            let repeat = center.changeRepeatModeCommand();
            commands.add_handler(repeat.into_super(), repeat_handler(sender.clone()));

            let forward = center.skipForwardCommand();
            set_interval(&forward, intervals.forward);
            commands.add_handler(forward.into_super(), skip_handler(sender.clone(), true));

            let backward = center.skipBackwardCommand();
            set_interval(&backward, intervals.backward);
            commands.add_handler(backward.into_super(), skip_handler(sender.clone(), false));

            let position = center.changePlaybackPositionCommand();
            commands.add_handler(position.into_super(), position_handler(sender.clone()));

            let rate = center.changePlaybackRateCommand();
            let supported = [
                NSNumber::new_f64(0.5),
                NSNumber::new_f64(1.0),
                NSNumber::new_f64(1.5),
                NSNumber::new_f64(2.0),
            ];
            let rates = NSArray::from_retained_slice(&supported);
            rate.setSupportedPlaybackRates(&rates);
            commands.add_handler(rate.into_super(), rate_handler(sender));
        }
        commands
    }

    unsafe fn add_simple(
        &mut self,
        command: Retained<MPRemoteCommand>,
        action: RemoteMediaAction,
        sender: Dispatch,
    ) {
        // SAFETY: the caller owns the command on the UI thread and the handler only queues actions.
        unsafe { self.add_handler(command, move |_| sender.enqueue(action.clone())) };
    }

    unsafe fn add_handler(
        &mut self,
        command: Retained<MPRemoteCommand>,
        handler: impl Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus + 'static,
    ) {
        let block: RcBlock<HandlerBlock> = RcBlock::new(handler);
        // SAFETY: the UI thread retains the command and MediaPlayer copies the callback block.
        let target = unsafe { command.addTargetWithHandler(&block) };
        // SAFETY: the target is registered on the same live command on the UI thread.
        unsafe { command.setEnabled(true) };
        self.targets.push(RegisteredTarget { command, target });
    }
}

unsafe fn set_interval(command: &MPSkipIntervalCommand, interval: Option<f64>) {
    let interval = interval
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(NSNumber::new_f64);
    let values = match interval {
        Some(interval) => NSArray::from_retained_slice(&[interval]),
        None => NSArray::<NSNumber>::from_slice(&[]),
    };
    // SAFETY: the retained array contains only valid positive interval numbers.
    unsafe { command.setPreferredIntervals(&values) };
}

impl Drop for Commands {
    fn drop(&mut self) {
        for target in self.targets.drain(..) {
            // SAFETY: each token is returned by addTargetWithHandler and is
            // retained until it is removed from the same command object.
            unsafe {
                target.command.removeTarget(Some(&target.target));
            }
        }
    }
}

fn repeat_handler(
    sender: Dispatch,
) -> impl Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus + 'static {
    move |event| {
        // SAFETY: MediaPlayer passes a live command-event object for this callback.
        let event = unsafe { event.as_ref() };
        if event
            .downcast_ref::<MPChangeRepeatModeCommandEvent>()
            .is_none()
        {
            return MPRemoteCommandHandlerStatus::CommandFailed;
        }
        sender.enqueue(RemoteMediaAction::Repeat)
    }
}

fn skip_handler(
    sender: Dispatch,
    forward: bool,
) -> impl Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus + 'static {
    move |event| {
        // SAFETY: MediaPlayer passes a live command-event object for this callback.
        let event = unsafe { event.as_ref() };
        let Some(event) = event.downcast_ref::<MPSkipIntervalCommandEvent>() else {
            return MPRemoteCommandHandlerStatus::CommandFailed;
        };
        // SAFETY: the typed event was checked immediately above.
        let interval = unsafe { event.interval() };
        sender.enqueue(if forward {
            RemoteMediaAction::Forward(interval)
        } else {
            RemoteMediaAction::Backward(interval)
        })
    }
}

fn position_handler(
    sender: Dispatch,
) -> impl Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus + 'static {
    move |event| {
        // SAFETY: MediaPlayer passes a live command-event object for this callback.
        let event = unsafe { event.as_ref() };
        let Some(event) = event.downcast_ref::<MPChangePlaybackPositionCommandEvent>() else {
            return MPRemoteCommandHandlerStatus::CommandFailed;
        };
        // SAFETY: the typed event was checked immediately above.
        let position = unsafe { event.positionTime() };
        sender.enqueue(RemoteMediaAction::Position(position))
    }
}

fn rate_handler(
    sender: Dispatch,
) -> impl Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus + 'static {
    move |event| {
        // SAFETY: MediaPlayer passes a live command-event object for this callback.
        let event = unsafe { event.as_ref() };
        let Some(event) = event.downcast_ref::<MPChangePlaybackRateCommandEvent>() else {
            return MPRemoteCommandHandlerStatus::CommandFailed;
        };
        // SAFETY: the typed event was checked immediately above.
        let rate = unsafe { event.playbackRate() };
        sender.enqueue(RemoteMediaAction::Rate(rate))
    }
}
