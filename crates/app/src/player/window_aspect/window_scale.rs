//! Reconcile live engine scale requests with the confirmed main player size.

use super::{
    MediaGeometry, WindowTarget, defer_window_update, manual_size_context, resize_centered,
    resize_overlay, window_limits, with_target_window,
};
use crate::PlayerWindow;
use riina_core::{
    Command, Playback, window_aspect::PixelSize, window_resize::engine_window_scale_target,
};
use riina_mpv::CommandSender;
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default)]
pub(super) struct Bridge {
    target: RefCell<Option<Binding>>,
    commands: RefCell<Option<CommandSender>>,
    video: Cell<Option<(u64, u32)>>,
    engine: Cell<EngineScale>,
    requested: Cell<Option<f64>>,
    confirmed_size: Cell<Option<PixelSize>>,
    scheduled: Rc<Cell<bool>>,
}

struct Binding {
    window: WindowTarget,
    last_size: Rc<Cell<PixelSize>>,
}

impl Bridge {
    pub(super) fn install(&self, window: WindowTarget, last_size: Rc<Cell<PixelSize>>) {
        self.target.replace(Some(Binding { window, last_size }));
    }

    pub(super) fn bind(&self, commands: CommandSender) {
        self.commands.replace(Some(commands));
    }

    pub(super) fn observe(
        &self,
        app: &PlayerWindow,
        media: &MediaGeometry,
        playback: &Playback,
        ready_video: bool,
    ) {
        let video = playback.video.as_ref().and_then(|video| {
            (ready_video && playback.phase.has_loaded_file() && video.w > 0)
                .then_some((playback.generation, video.w))
        });
        let changed = self.video.replace(video) != video;
        if changed {
            self.requested.set(None);
        }
        let mut engine = self.engine.get();
        let request = engine.observe(playback.window_scale, playback.window_scale_write_settled);
        self.engine.set(engine);
        // The initial engine default must leave the saved opening geometry in charge.
        if !changed
            && video.is_some()
            && let Some(request) = request
        {
            self.requested.set(Some(request));
        }
        if changed || self.requested.get().is_some() {
            self.schedule(app, media);
        }
    }

    pub(super) fn schedule(&self, app: &PlayerWindow, media: &MediaGeometry) {
        if self.video.get().is_none() {
            return;
        }
        let source = media.clone();
        defer_window_update(app, &self.scheduled, move |app| {
            source.0.scale.update(&app, &source)
        });
    }

    pub(super) fn confirm_resize(
        &self,
        app: &PlayerWindow,
        media: &MediaGeometry,
        size: PixelSize,
    ) {
        // A compositor resize can become visible before winit's size getter
        // reflects the configure acknowledged by the window event.
        self.confirmed_size.set(Some(size));
        self.schedule(app, media);
    }

    fn update(&self, app: &PlayerWindow, media: &MediaGeometry) {
        let confirmed = self.confirmed_size.take();
        let Some((_, width)) = self.video.get() else {
            return;
        };
        if app
            .global::<riina_ui::PlayerMusicModeState>()
            .get_music_mode()
        {
            self.requested.set(None);
            return;
        }
        let target = self.target.borrow();
        let Some(binding) = target.as_ref() else {
            return;
        };
        with_target_window(&binding.window, app, |window| {
            let Some(maximum) = window_limits(app, window) else {
                self.requested.set(None);
                return;
            };
            if media.resize_pending() {
                return;
            }
            let Some(current) = confirmed.or_else(|| {
                window.with_winit_window(|native| {
                    let inner = native.inner_size();
                    PixelSize {
                        width: inner.width,
                        height: inner.height,
                    }
                })
            }) else {
                return;
            };
            if let Some(request) = self.requested.take() {
                let context = manual_size_context(app, window, current, maximum);
                if let Some(target) = engine_window_scale_target(&context, request)
                    && target != current
                {
                    resize_centered(
                        window,
                        current,
                        target,
                        resize_overlay(&binding.window, app),
                    );
                    binding.window.record_resize(app, window, current, target);
                    binding.last_size.set(target);
                    // Report the native size when the window accepts this request.
                    return;
                }
            }
            // IINA reports logical frame width relative to the decoded source width.
            let factor =
                f64::from(current.width) / f64::from(window.scale_factor()) / f64::from(width);
            if current.width > 0 && factor.is_finite() {
                self.publish(app, factor.clamp(0.001, 100.0));
            }
        });
    }

    fn publish(&self, app: &PlayerWindow, factor: f64) {
        let commands = self.commands.borrow();
        let Some(commands) = commands.as_ref() else {
            return;
        };
        let mut engine = self.engine.get();
        if same_scale(engine.expected(), Some(factor)) {
            return;
        }
        let revision = engine.sent + 1;
        match commands.send(Command::SetWindowScale { factor, revision }) {
            Ok(()) => {
                engine.sent = revision;
                engine.sent_factor = Some(factor);
                self.engine.set(engine);
            }
            Err(error) => crate::diagnostics::report(app, error),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct EngineScale {
    settled: u64,
    observed: Option<f64>,
    sent: u64,
    sent_factor: Option<f64>,
}

impl EngineScale {
    fn expected(self) -> Option<f64> {
        if self.settled < self.sent {
            self.sent_factor
        } else {
            self.observed
        }
    }

    fn observe(&mut self, value: Option<f64>, settled: u64) -> Option<f64> {
        if settled < self.sent {
            return None;
        }
        let value = value.filter(|value| (0.001..=100.0).contains(value));
        let completed = self.settled < self.sent;
        let changed = !same_scale(self.observed, value);
        self.settled = settled;
        self.observed = value;
        // Once the last local write settles, its read can contain a newer
        // request from another libmpv client. A matching echo has no intent.
        if completed && same_scale(self.sent_factor, value) {
            None
        } else if changed || completed {
            value
        } else {
            None
        }
    }
}

fn same_scale(left: Option<f64>, right: Option<f64>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => (left - right).abs() <= 1e-9,
        _ => left.is_none() && right.is_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settled_scale_ignores_earlier_echoes_and_keeps_a_newer_engine_request() {
        let mut engine = EngineScale {
            sent: 2,
            sent_factor: Some(1.25),
            ..EngineScale::default()
        };
        assert_eq!(engine.expected(), Some(1.25));
        assert_eq!(engine.observe(Some(1.5), 1), None);
        assert_eq!(engine.observe(Some(1.25), 2), None);
        assert_eq!(engine.observe(Some(1.5), 2), Some(1.5));
        assert_eq!(engine.observe(Some(1.5), 2), None);
        engine.sent = 3;
        engine.sent_factor = Some(2.0);
        assert_eq!(engine.observe(Some(0.5), 3), Some(0.5));
        assert_eq!(engine.expected(), Some(0.5));
    }
}
