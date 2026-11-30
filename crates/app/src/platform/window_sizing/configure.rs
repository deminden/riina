use riina_core::window_aspect::PixelSize;
use slint::{
    PhysicalSize, Window,
    winit_030::{
        WinitWindowAccessor,
        winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
    },
};
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

const CONFIGURE_LIMIT: Duration = Duration::from_millis(500);

/// Winit applies a floating Wayland size locally before the next buffer commit.
/// A configure for the previous commit can then overwrite the newer local size.
#[derive(Default)]
pub(crate) struct ResizeRequests(RefCell<Vec<(PixelSize, Instant)>>);

impl ResizeRequests {
    pub(crate) fn record(&self, window: &Window, previous: PixelSize, target: PixelSize) {
        if target == previous {
            return;
        }
        let wayland = window.with_winit_window(|native| {
            native
                .window_handle()
                .is_ok_and(|handle| matches!(handle.as_raw(), RawWindowHandle::Wayland(_)))
        });
        if wayland == Some(true) && window.size() == PhysicalSize::new(target.width, target.height)
        {
            self.push(previous, target, Instant::now());
        } else {
            self.clear();
        }
    }

    pub(crate) fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    pub(crate) fn restore_latest(&self, window: &Window, size: PixelSize) -> bool {
        if let Some(target) = self.superseded(size, Instant::now()) {
            let size = PhysicalSize::new(target.width, target.height);
            window.set_size(size);
            return window.size() == size;
        }
        false
    }

    fn push(&self, previous: PixelSize, target: PixelSize, now: Instant) {
        let mut requests = self.0.borrow_mut();
        if requests.last().is_some_and(|(size, _)| *size != previous) {
            requests.clear();
        }
        requests
            .retain(|(size, sent)| *size != target && now.duration_since(*sent) <= CONFIGURE_LIMIT);
        requests.push((target, now));
    }

    fn superseded(&self, size: PixelSize, now: Instant) -> Option<PixelSize> {
        let mut requests = self.0.borrow_mut();
        requests.retain(|(_, sent)| now.duration_since(*sent) <= CONFIGURE_LIMIT);
        let (target, _) = *requests.last()?;
        if size != target
            && let Some(index) = requests
                .iter()
                .position(|(requested, _)| *requested == size)
        {
            // Correct each identifiable stale acknowledgement at most once.
            requests.remove(index);
            return Some(target);
        }
        // A confirmed target or an unrelated compositor resize settles the chain.
        requests.clear();
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANUAL: PixelSize = PixelSize {
        width: 1280,
        height: 720,
    };
    const CANVAS: PixelSize = PixelSize {
        width: 960,
        height: 540,
    };
    const VIDEO: PixelSize = PixelSize {
        width: 800,
        height: 450,
    };

    #[test]
    fn superseded_configure_replays_the_latest_size_once() {
        let now = Instant::now();
        let requests = ResizeRequests::default();
        requests.push(MANUAL, CANVAS, now);
        requests.push(CANVAS, VIDEO, now);
        assert_eq!(requests.superseded(CANVAS, now), Some(VIDEO));
        assert_eq!(requests.superseded(CANVAS, now), None);
    }

    #[test]
    fn unrelated_confirmed_and_expired_configures_settle_the_chain() {
        let now = Instant::now();
        let requests = ResizeRequests::default();
        for (size, elapsed) in [
            (MANUAL, Duration::ZERO),
            (VIDEO, Duration::ZERO),
            (CANVAS, CONFIGURE_LIMIT + Duration::from_millis(1)),
        ] {
            requests.push(MANUAL, CANVAS, now);
            requests.push(CANVAS, VIDEO, now);
            let observed = now + elapsed;
            assert_eq!(requests.superseded(size, observed), None);
            assert_eq!(requests.superseded(CANVAS, observed), None);
        }
    }
}
