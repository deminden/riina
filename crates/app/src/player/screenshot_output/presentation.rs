//! Keep screenshot file ownership and decoding separate from playback projection.
use super::{Capture, Scratch, decode};
use crate::{PlaybackStore, PlayerWindow};
use riina_core::{CapturedFrame, Phase, Playback, sync::lock};
use riina_ui::{PlayerCropState, PlayerOsdState, PlayerPreferences};
use slint::ComponentHandle;
use std::{
    collections::VecDeque,
    path::Path,
    sync::{Arc, Mutex},
};

pub(crate) struct Output {
    app: slint::Weak<PlayerWindow>,
    playback: PlaybackStore,
    scratch: Arc<Scratch>,
    queue: Mutex<Queue>,
}

#[derive(Default)]
struct Queue {
    processing: bool,
    pending: VecDeque<Request>,
}

struct Request {
    capture: Capture,
    obsolete: Vec<String>,
    feedback: Feedback,
    copy: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Feedback {
    None,
    Captured,
    Preview,
}

struct Ready {
    capture: Capture,
    has_file: bool,
    preview: Option<Preview>,
    clipboard: Option<Result<CapturedFrame, &'static str>>,
}

struct Preview {
    frame: CapturedFrame,
    width: f32,
    height: f32,
}

impl Output {
    pub(crate) fn new(app: &PlayerWindow, playback: PlaybackStore, scratch: Arc<Scratch>) -> Self {
        Self {
            app: app.as_weak(),
            playback,
            scratch,
            queue: Mutex::default(),
        }
    }

    pub(crate) fn submit(self: &Arc<Self>, app: &PlayerWindow, completed: Vec<Capture>) {
        if completed.is_empty() {
            return;
        }
        let prefs = app.global::<PlayerPreferences>();
        let feedback = if prefs.get_screenshot_show_preview() && shows_feedback(app) {
            Feedback::Preview
        } else {
            Feedback::Captured
        };
        let copy = prefs.get_screenshot_copy_to_clipboard();
        let latest = lock(&self.playback)
            .latest_screenshot
            .as_ref()
            .map(|capture| capture.sequence);
        {
            let mut queue = lock(&self.queue);
            for capture in completed {
                queue.push(Request {
                    feedback: if latest == Some(capture.sequence) {
                        feedback
                    } else {
                        Feedback::None
                    },
                    capture,
                    obsolete: Vec::new(),
                    copy,
                });
            }
        }
        self.start_next(app);
    }

    fn start_next(self: &Arc<Self>, app: &PlayerWindow) {
        if !lock(&self.queue).reserve() {
            return;
        }
        let worker = self.clone();
        if let Err(error) = crate::background::spawn_named("riina-screenshot", move || worker.run())
        {
            self.cancel_pending();
            crate::diagnostics::report(app, format!("Could not process the screenshot: {error}"));
            if shows_feedback(app) {
                show_captured(app);
            }
        }
    }

    fn run(self: Arc<Self>) {
        let Some(request) = lock(&self.queue).pending.pop_front() else {
            return;
        };
        let ready = request.process(&self.scratch);
        let output = self.clone();
        // Wait for clipboard ownership to transfer before decoding another frame.
        if slint::invoke_from_event_loop(move || output.deliver(ready)).is_err() {
            self.cancel_pending();
        }
    }

    fn deliver(self: &Arc<Self>, ready: Ready) {
        let Some(app) = self.app.upgrade() else {
            self.cancel_pending();
            return;
        };
        if let Some(pixels) = &ready.clipboard {
            let result = pixels
                .as_ref()
                .map_err(|error| (*error).to_owned())
                .and_then(crate::platform::clipboard::copy_pixels);
            if let Err(error) = result {
                crate::diagnostics::report(&app, format!("Could not copy screenshot: {error}"));
            }
        }
        if matches_current(&ready.capture, &lock(&self.playback)) && shows_feedback(&app) {
            ready.present(&app);
        }
        lock(&self.queue).processing = false;
        self.start_next(&app);
    }

    fn cancel_pending(&self) {
        let pending = std::mem::take(&mut *lock(&self.queue)).pending;
        for mut request in pending {
            request.obsolete.push(request.capture.path);
            self.scratch.remove_completed(&request.obsolete);
        }
    }
}

impl Queue {
    fn push(&mut self, mut request: Request) {
        let supersedes_feedback = request.feedback != Feedback::None;
        if self.pending.back().is_some_and(|back| {
            !back.copy && (supersedes_feedback || back.feedback == Feedback::None)
        }) && let Some(old) = self.pending.pop_back()
        {
            request.obsolete.extend(old.obsolete);
            request.obsolete.push(old.capture.path);
        }
        if supersedes_feedback && let Some(back) = self.pending.back_mut() {
            back.feedback = Feedback::None;
        }
        self.pending.push_back(request);
    }

    fn reserve(&mut self) -> bool {
        if self.processing || self.pending.is_empty() {
            return false;
        }
        self.processing = true;
        true
    }
}

impl Request {
    fn process(mut self, scratch: &Scratch) -> Ready {
        let path = Path::new(&self.capture.path);
        let has_file = !scratch.owns(path);
        let show_preview = self.feedback == Feedback::Preview;
        let pixels = (show_preview || self.copy)
            .then(|| decode::load(path))
            .flatten();
        let preview = show_preview
            .then(|| pixels.as_ref().and_then(Preview::new))
            .flatten();
        if !has_file {
            self.obsolete.push(self.capture.path.clone());
        }
        scratch.remove_completed(&self.obsolete);
        Ready {
            capture: self.capture,
            has_file,
            preview,
            clipboard: self
                .copy
                .then(|| pixels.ok_or("the captured image could not be decoded")),
        }
    }
}

impl Preview {
    fn new(pixels: &CapturedFrame) -> Option<Self> {
        let (width, height) = crate::screenshot_osd::preview_size(pixels.width, pixels.height);
        Some(Self {
            frame: pixels.downsample_to_fit(900, 600).ok()?,
            width,
            height,
        })
    }
}

impl Ready {
    fn present(self, app: &PlayerWindow) {
        let Some(preview) = self.preview.filter(|_| {
            app.global::<PlayerPreferences>()
                .get_screenshot_show_preview()
        }) else {
            // Capture succeeded even if its pixels could not be displayed.
            show_captured(app);
            return;
        };
        let pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
            &preview.frame.rgba,
            preview.frame.width,
            preview.frame.height,
        );
        let osd = app.global::<PlayerOsdState>();
        osd.set_screenshot_preview_image(slint::Image::from_rgba8(pixels));
        osd.set_screenshot_preview_width(preview.width);
        osd.set_screenshot_preview_height(preview.height);
        osd.set_screenshot_preview_path(if self.has_file {
            self.capture.path.into()
        } else {
            Default::default()
        });
        app.invoke_show_screenshot_preview();
    }
}

fn show_captured(app: &PlayerWindow) {
    crate::player_ui::show_osd_message(
        app,
        app.global::<riina_ui::PlaybackFeedbackText>()
            .get_screenshot_captured(),
        false,
    );
}

fn shows_feedback(app: &PlayerWindow) -> bool {
    crate::player::presentation::playback_osd_allowed(app)
        && !app.global::<PlayerCropState>().get_crop_editing()
}

fn matches_current(capture: &Capture, state: &Playback) -> bool {
    capture.generation == state.generation
        && state.latest_screenshot.as_ref() == Some(capture)
        && !matches!(state.phase, Phase::Loading | Phase::Stopped | Phase::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(sequence: u64) -> Request {
        Request {
            capture: Capture {
                generation: 3,
                sequence,
                path: format!("{sequence}.png"),
            },
            obsolete: Vec::new(),
            feedback: Feedback::Preview,
            copy: true,
        }
    }

    #[test]
    fn busy_worker_keeps_clipboard_jobs_and_retires_preview_only_paths() {
        let mut queue = Queue::default();
        queue.push(request(1));
        assert!(queue.reserve());
        assert_eq!(queue.pending.pop_front().unwrap().capture.sequence, 1);
        queue.push(request(2));
        queue.push(Request {
            copy: false,
            ..request(3)
        });
        queue.push(request(4));
        assert!(!queue.reserve());
        let copy = queue.pending.pop_front().unwrap();
        assert_eq!(copy.capture.sequence, 2);
        assert!(copy.copy && copy.feedback == Feedback::None);
        let latest = queue.pending.pop_front().unwrap();
        assert_eq!(latest.capture.sequence, 4);
        assert!(latest.copy && latest.feedback == Feedback::Preview);
        assert_eq!(latest.obsolete, ["3.png"]);
        assert!(queue.pending.is_empty());
    }

    #[test]
    fn late_clipboard_completion_keeps_the_current_pending_preview() {
        let mut queue = Queue::default();
        queue.push(Request {
            copy: false,
            ..request(1)
        });
        queue.push(Request {
            feedback: Feedback::None,
            ..request(2)
        });
        let preview = queue.pending.pop_front().unwrap();
        assert_eq!(preview.capture.sequence, 1);
        assert!(!preview.copy && preview.feedback == Feedback::Preview);
        assert!(queue.pending.pop_front().unwrap().copy);
    }

    #[test]
    fn only_the_current_captures_feedback_can_reach_the_player() {
        let capture = request(2).capture;
        let mut state = Playback {
            generation: 3,
            completed_screenshots: 3,
            latest_screenshot: Some(capture.clone()),
            phase: Phase::Paused,
            ..Playback::default()
        };
        assert!(matches_current(&capture, &state));
        state.latest_screenshot = Some(request(4).capture);
        assert!(!matches_current(&capture, &state));
        state.latest_screenshot = Some(capture.clone());
        state.begin_load();
        assert!(!matches_current(&capture, &state));
    }
}
