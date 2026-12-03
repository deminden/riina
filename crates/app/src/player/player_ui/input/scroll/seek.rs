//! A seek gesture owns any temporary pause for its original media only.
use crate::{PlaybackStore, PlayerWindow, player_ui::media_scope::MediaScope};
use riina_core::{Command, Phase, Playback};
use riina_mpv::CommandSender;
use slint::ComponentHandle;
use std::cell::Cell;

#[derive(Clone, Copy)]
struct Pointer {
    media: MediaScope,
    paused: bool,
}

#[derive(Clone, Copy, Default)]
enum Finger {
    #[default]
    Idle,
    AwaitingRoute,
    Active {
        media: MediaScope,
        paused: bool,
    },
    Retired,
}

#[derive(Default)]
pub(crate) struct Gesture {
    finger: Cell<Finger>,
    pointer: Cell<Option<Pointer>>,
    momentum: Cell<Option<MediaScope>>,
    resume_on_focus: Cell<Option<MediaScope>>,
}

#[derive(Clone, Copy)]
pub(super) enum End {
    Completed,
    Interrupted,
    FocusLost,
    SurfaceChanged,
}

#[derive(Clone, Copy)]
pub(super) enum Input {
    Wheel,
    Finger,
    Momentum,
}

impl Gesture {
    pub(crate) fn owns_pause(&self, app: &PlayerWindow, playback: &Playback) -> bool {
        let current = |media: MediaScope| media.matches(app, playback);
        matches!(self.finger.get(), Finger::Active { media, paused: true } if current(media))
            || self
                .pointer
                .get()
                .is_some_and(|p| p.paused && current(p.media))
            || self.resume_on_focus.get().is_some_and(current)
    }

    pub(crate) fn retire(&self) {
        self.pointer.set(None);
        self.retire_scroll();
    }

    fn retire_scroll(&self) {
        self.finger.set(Finger::Retired);
        self.momentum.set(None);
        self.resume_on_focus.set(None);
    }

    pub(crate) fn start_pointer(
        &self,
        app: &PlayerWindow,
        player: &CommandSender,
        playback: &PlaybackStore,
        playhead: bool,
    ) {
        if self.pointer_active() {
            return;
        }
        let state = riina_core::sync::lock(playback);
        if !state.timeline_seekable() {
            return;
        }
        let media = MediaScope::current(app, &state);
        let inherited_pause = playhead && self.owns_pause(app, &state);
        let should_pause = playhead && can_pause(&state);
        drop(state);
        let paused =
            inherited_pause || should_pause && send(app, player, media, Command::SetPaused(true));
        if playhead {
            self.retire_scroll();
        }
        self.pointer.set(Some(Pointer { media, paused }));
    }

    pub(super) fn pointer_active(&self) -> bool {
        self.pointer.get().is_some()
    }

    pub(crate) fn timeline_target(&self, app: &PlayerWindow, state: &Playback) -> Option<u64> {
        let owner = self
            .pointer
            .get()
            .map_or_else(|| MediaScope::current(app, state), |p| p.media);
        (state.timeline_seekable() && owner.matches(app, state)).then_some(owner.generation)
    }

    pub(crate) fn end_pointer(
        &self,
        app: &PlayerWindow,
        player: &CommandSender,
        playback: &PlaybackStore,
    ) {
        self.finish_pointer(app, player, playback, End::Completed);
    }

    pub(super) fn finish_pointer(
        &self,
        app: &PlayerWindow,
        player: &CommandSender,
        playback: &PlaybackStore,
        reason: End,
    ) -> bool {
        let Some(pointer) = self.pointer.take() else {
            return false;
        };
        if pointer.paused {
            self.release_pause(app, player, playback, pointer.media, reason);
        }
        true
    }

    pub(super) fn begin(&self) {
        self.finger.set(Finger::AwaitingRoute);
    }

    pub(super) fn mouse_wheel(&self) {
        self.finger.set(Finger::Idle);
    }

    pub(super) fn claim(
        &self,
        app: &PlayerWindow,
        player: &CommandSender,
        playback: &PlaybackStore,
        seeking: bool,
    ) {
        if !matches!(self.finger.get(), Finger::AwaitingRoute) {
            return;
        }
        let state = riina_core::sync::lock(playback);
        let media = MediaScope::current(app, &state);
        let should_pause = seeking && can_pause(&state);
        drop(state);
        let paused = should_pause && send(app, player, media, Command::SetPaused(true));
        self.finger.set(Finger::Active { media, paused });
    }

    pub(super) fn finish(
        &self,
        app: &PlayerWindow,
        player: &CommandSender,
        playback: &PlaybackStore,
        reason: End,
    ) {
        let finger = self.finger.get();
        // Unphased devices can deliver motion without a preceding start.
        if !matches!((reason, finger), (End::SurfaceChanged, Finger::Idle)) {
            self.finger.set(Finger::Retired);
        }
        if !matches!(reason, End::Completed) {
            self.momentum.set(None);
        }
        let Finger::Active { media, paused } = finger else {
            return;
        };
        if matches!(reason, End::Completed) {
            self.momentum.set(Some(media));
        }
        if paused {
            self.release_pause(app, player, playback, media, reason);
        }
    }

    fn release_pause(
        &self,
        app: &PlayerWindow,
        player: &CommandSender,
        playback: &PlaybackStore,
        media: MediaScope,
        reason: End,
    ) {
        if matches!(reason, End::FocusLost)
            && app
                .global::<riina_ui::PlayerPreferences>()
                .get_pause_when_inactive()
        {
            self.resume_on_focus.set(Some(media));
        } else {
            resume(app, player, playback, media);
        }
    }

    pub(super) fn focus_returned(
        &self,
        app: &PlayerWindow,
        player: &CommandSender,
        playback: &PlaybackStore,
    ) {
        if let Some(media) = self.resume_on_focus.take() {
            resume(app, player, playback, media);
        }
    }

    pub(super) fn seek(
        &self,
        app: &PlayerWindow,
        player: &CommandSender,
        playback: &PlaybackStore,
        input: Input,
        command: Command,
    ) {
        let current = || Some(MediaScope::current(app, &riina_core::sync::lock(playback)));
        let media = match input {
            Input::Finger => match self.finger.get() {
                Finger::Active { media, .. } => Some(media),
                Finger::Retired => None,
                Finger::Idle | Finger::AwaitingRoute => current(),
            },
            Input::Momentum => self.momentum.get(),
            Input::Wheel => current(),
        };
        if let Some(media) = media {
            send(app, player, media, command);
        }
    }
}

fn send(app: &PlayerWindow, player: &CommandSender, media: MediaScope, command: Command) -> bool {
    if !media.request_is_current(app) {
        return false;
    }
    if let Err(error) = player.send_for_media(media.generation, command) {
        crate::diagnostics::report(app, error);
        return false;
    }
    true
}

fn resume(app: &PlayerWindow, player: &CommandSender, playback: &PlaybackStore, media: MediaScope) {
    let state = riina_core::sync::lock(playback);
    let current = media.matches(app, &state)
        && matches!(
            state.phase,
            Phase::Playing | Phase::Paused | Phase::Seeking | Phase::Buffering
        );
    drop(state);
    if current {
        send(app, player, media, Command::SetPaused(false));
    }
}

fn can_pause(playback: &Playback) -> bool {
    // IINA's playback state remains playing during an unpaused seek or cache stall.
    playback.seekable
        && !playback.paused
        && matches!(
            playback.phase,
            Phase::Playing | Phase::Seeking | Phase::Buffering
        )
}
