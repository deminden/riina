//! Repeating Slint timers that a debug build can count.
//!
//! Every production `TimerMode::Repeated` timer is a [`RepeatingTimer`], so the
//! debug dump and the leak test can see how many are running on the UI thread.
use std::{ops::Deref, rc::Rc};

/// A Slint timer started with `TimerMode::Repeated`.
pub(crate) struct RepeatingTimer(Rc<slint::Timer>);

impl Default for RepeatingTimer {
    fn default() -> Self {
        let timer = Rc::new(slint::Timer::default());
        #[cfg(debug_assertions)]
        registry::register(&timer);
        Self(timer)
    }
}

impl Deref for RepeatingTimer {
    type Target = slint::Timer;

    fn deref(&self) -> &slint::Timer {
        &self.0
    }
}

/// The number of running repeating timers on this thread, in debug builds only.
pub(crate) fn active_count() -> Option<usize> {
    #[cfg(debug_assertions)]
    let count = Some(registry::running());
    #[cfg(not(debug_assertions))]
    let count = None;
    count
}

#[cfg(debug_assertions)]
mod registry {
    use std::{
        cell::RefCell,
        rc::{Rc, Weak},
    };

    thread_local! {
        static TIMERS: RefCell<Vec<Weak<slint::Timer>>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn register(timer: &Rc<slint::Timer>) {
        TIMERS.with_borrow_mut(|timers| {
            timers.retain(|timer| timer.strong_count() != 0);
            timers.push(Rc::downgrade(timer));
        });
    }

    pub(super) fn running() -> usize {
        TIMERS.with_borrow(|timers| {
            timers
                .iter()
                .filter_map(Weak::upgrade)
                .filter(|timer| timer.running())
                .count()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{RepeatingTimer, active_count};
    use std::time::Duration;

    #[test]
    fn counts_only_running_timers_that_are_still_owned() {
        let idle = active_count();
        let first = RepeatingTimer::default();
        let second = RepeatingTimer::default();
        first.start(slint::TimerMode::Repeated, Duration::from_secs(60), || {});
        second.start(slint::TimerMode::Repeated, Duration::from_secs(60), || {});
        assert_eq!(active_count(), idle.map(|idle| idle + 2));
        first.stop();
        assert_eq!(active_count(), idle.map(|idle| idle + 1));
        drop(second);
        assert_eq!(active_count(), idle);
    }
}
