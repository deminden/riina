//! Collect outgoing and incoming transition frames around playlist navigation.
use crate::repeating_timer::RepeatingTimer;
use crate::{NativeVideoHost, PlayerWindow, platform, transition_frame};
use riina_core::{Command, Playback, sync::lock};
use riina_mpv::CommandSender;
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const SAMPLE_INTERVAL: Duration = Duration::from_millis(40);
const INCOMING_SURFACE_STABLE_FOR: Duration = Duration::from_millis(100);
const MANUAL_TRANSITION_CAPTURE_TIMEOUT: Duration = Duration::from_millis(500);

struct NavigationRequest {
    requested_at: Instant,
    release: Box<dyn FnOnce()>,
}

#[derive(Clone)]
pub(in crate::player) struct NavigationCapture {
    request: Rc<RefCell<Option<NavigationRequest>>>,
    timer: Weak<RepeatingTimer>,
    playback: crate::PlaybackStore,
}

impl NavigationCapture {
    pub(in crate::player) fn start(
        &self,
        sender: &CommandSender,
        release: impl FnOnce() + 'static,
    ) {
        // Audio and a file that is still opening leave no picture to retain.
        let has_picture = lock(&self.playback).has_picture();
        let Some(timer) = self.timer.upgrade().filter(|_| has_picture) else {
            release();
            return;
        };
        *self.request.borrow_mut() = Some(NavigationRequest {
            requested_at: Instant::now(),
            release: Box::new(release),
        });
        if let Err(error) = sender.send(Command::CaptureTransitionFrame) {
            crate::diagnostics::warn!("Could not capture the outgoing video frame: {error}");
            let request = self.request.borrow_mut().take();
            if let Some(request) = request {
                (request.release)();
            }
        } else if !timer.running() {
            timer.restart();
        }
    }

    pub(in crate::player) fn cancel(&self) {
        self.request.borrow_mut().take();
    }
}

/// The media whose picture is on screen, as recorded by the sampler.
pub(super) fn released(generation: &AtomicU64) -> Option<u64> {
    match generation.load(Ordering::Acquire) {
        u64::MAX => None,
        generation => Some(generation),
    }
}

pub(super) fn hide_cover(app: &PlayerWindow) {
    let video = app.rendered_video();
    // Keep the last opaque frame until the cover is disabled. Clearing it first
    // can expose the cover's black backing for one render.
    video.set_native_transition_frame(false);
    video.set_video_frame(slint::Image::default());
}

pub(super) struct TransitionTimer {
    timer: Rc<RepeatingTimer>,
    sampler: Rc<RefCell<Sampler>>,
}

impl TransitionTimer {
    pub(super) fn observe(&self, state: &Playback) {
        // Leave as soon as the outgoing frame arrives. The timer only bounds the wait.
        self.sampler.borrow().release_navigation(state);
        if !self.timer.running() && self.sampler.borrow().has_work(state, Instant::now()) {
            self.timer.restart();
        }
    }
}

pub(super) fn install(
    app: &PlayerWindow,
    capture_transition_first: bool,
    native: Option<&platform::NativePresentation>,
    command_sender: &CommandSender,
    latest_playback: &crate::PlaybackStore,
    transition_release_generation: &Arc<AtomicU64>,
) -> (Option<TransitionTimer>, Option<NavigationCapture>) {
    if !capture_transition_first {
        return (None, None);
    }
    let playback = latest_playback.clone();
    let timer = Rc::new(RepeatingTimer::default());
    let navigation = NavigationCapture {
        request: Rc::default(),
        timer: Rc::downgrade(&timer),
        playback: latest_playback.clone(),
    };
    let sampler = Rc::new(RefCell::new(Sampler {
        sender: command_sender.clone(),
        navigation: navigation.request.clone(),
        host: native.map(platform::NativePresentation::host),
        app: app.as_weak(),
        released_generation: transition_release_generation.clone(),
        outgoing_generation: None,
        outgoing_attempt: None,
        incoming_surface: None,
    }));
    let tick_sampler = sampler.clone();
    let weak_timer = navigation.timer.clone();
    timer.start(slint::TimerMode::Repeated, SAMPLE_INTERVAL, move || {
        let state = lock(&playback).clone();
        let mut sampler = tick_sampler.borrow_mut();
        sampler.sample(&state);
        if !sampler.has_work(&state, Instant::now())
            && let Some(timer) = weak_timer.upgrade()
        {
            timer.stop();
        }
    });
    timer.stop();
    (Some(TransitionTimer { timer, sampler }), Some(navigation))
}

struct Sampler {
    sender: CommandSender,
    navigation: Rc<RefCell<Option<NavigationRequest>>>,
    host: Option<slint::Weak<NativeVideoHost>>,
    app: slint::Weak<PlayerWindow>,
    released_generation: Arc<AtomicU64>,
    outgoing_generation: Option<u64>,
    outgoing_attempt: Option<(u64, Instant)>,
    incoming_surface: Option<IncomingSurface>,
}

struct IncomingSurface {
    generation: u64,
    size: slint::PhysicalSize,
    signature: u64,
    since: Instant,
}

impl Sampler {
    fn has_work(&self, state: &Playback, now: Instant) -> bool {
        self.navigation.borrow().is_some()
            || (state.transition_frame.generation != Some(state.generation)
                && transition_frame::outgoing_capture_due(
                    state,
                    self.outgoing_generation,
                    None,
                    now,
                ))
            || self.awaits_release(state)
    }

    fn awaits_release(&self, state: &Playback) -> bool {
        transition_frame::awaits_release(state, released(&self.released_generation))
    }

    fn sample(&mut self, state: &Playback) {
        self.release_navigation(state);
        self.capture_outgoing(state);
        self.release_cover(state, Instant::now());
    }

    fn release_navigation(&self, state: &Playback) {
        let mut pending = self.navigation.borrow_mut();
        let ready = pending.as_ref().is_some_and(|request| {
            state.transition_frame.generation == Some(state.generation)
                && state
                    .transition_frame
                    .captured_at
                    .is_some_and(|at| at >= request.requested_at)
                || request.requested_at.elapsed() >= MANUAL_TRANSITION_CAPTURE_TIMEOUT
        });
        if !ready {
            return;
        }
        let navigation = pending.take();
        drop(pending);
        if let Some(request) = navigation {
            (request.release)();
        }
    }

    fn capture_outgoing(&mut self, state: &Playback) {
        if state.transition_frame.generation == Some(state.generation) {
            // A successful reply confirms that the frame survived D3D11 reconfiguration.
            self.outgoing_generation = Some(state.generation);
            self.outgoing_attempt = None;
        }
        let now = Instant::now();
        if !transition_frame::outgoing_capture_due(
            state,
            self.outgoing_generation,
            self.outgoing_attempt,
            now,
        ) {
            return;
        }
        // Retry while time remains before the playlist advances.
        match self.sender.send(Command::CaptureTransitionFrame) {
            Ok(()) => self.outgoing_attempt = Some((state.generation, now)),
            Err(error) => {
                self.outgoing_attempt = None;
                crate::diagnostics::warn!("Could not retain the outgoing video frame: {error}");
            }
        }
    }

    /// Reveal the native window once it has shown the new video at its final size.
    fn release_cover(&mut self, state: &Playback, now: Instant) {
        if !self.awaits_release(state) {
            return;
        }
        let shown = self.surface_is_stable(state.generation, now)
            && transition_frame::incoming_picture_settled(state, now);
        if !shown && !transition_frame::cover_expired(state, now) {
            return;
        }
        self.released_generation
            .store(state.generation, Ordering::Release);
        // A paused file may send no further report that would remove the cover.
        if let Some(app) = self.app.upgrade() {
            hide_cover(&app);
        }
    }

    fn surface_is_stable(&mut self, generation: u64, now: Instant) -> bool {
        let Some(host) = self.host.as_ref().and_then(slint::Weak::upgrade) else {
            return false;
        };
        let size = host.window().size();
        let Some(signature) = platform::native_video_surface_signature(host.window()) else {
            self.incoming_surface = None;
            return false;
        };
        if let Some(previous) = &self.incoming_surface
            && previous.generation == generation
            && previous.size == size
            && previous.signature == signature
        {
            return now.duration_since(previous.since) >= INCOMING_SURFACE_STABLE_FOR;
        }
        self.incoming_surface = Some(IncomingSurface {
            generation,
            size,
            signature,
            since: now,
        });
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_core::{FrameSlot, Phase};
    use std::sync::mpsc::TryRecvError;

    #[test]
    fn outgoing_capture_wakes_near_the_end_and_stops_after_the_reply() {
        i_slint_backend_testing::init_no_event_loop();
        let playback = crate::PlaybackStore::default();
        let (commands, recording) = CommandSender::recording(4);
        let app = PlayerWindow::new().unwrap();
        let (timer, _) = install(
            &app,
            true,
            None,
            &commands,
            &playback,
            &Arc::new(AtomicU64::new(u64::MAX)),
        );
        let timer = timer.unwrap();
        let mut state = Playback {
            generation: 1,
            phase: Phase::Playing,
            video: Some(serde_json::from_value(serde_json::json!({ "w": 320, "h": 180 })).unwrap()),
            duration: Some(10.0),
            position: Some(5.0),
            ..Playback::default()
        };
        timer.observe(&state);
        assert!(!timer.timer.running());

        state.position = Some(9.0);
        *lock(&playback) = Arc::new(state.clone());
        timer.observe(&state);
        assert!(timer.timer.running());
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(39));
        assert_eq!(recording.commands.try_recv(), Err(TryRecvError::Empty));
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
        assert_eq!(
            recording.commands.try_recv(),
            Ok(Command::CaptureTransitionFrame)
        );

        state.transition_frame = FrameSlot {
            generation: Some(1),
            ..FrameSlot::default()
        };
        *lock(&playback) = Arc::new(state.clone());
        timer.observe(&state);
        i_slint_backend_testing::mock_elapsed_time(SAMPLE_INTERVAL);
        assert!(!timer.timer.running());
        assert_eq!(recording.commands.try_recv(), Err(TryRecvError::Empty));
    }
}
