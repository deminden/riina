//! Cancel filesystem work when its player or selected media is replaced.
use std::sync::{
    Arc, Weak,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub(super) struct MediaPreparation {
    current: Weak<AtomicBool>,
    drop: Weak<AtomicBool>,
    separate: Option<Arc<AtomicBool>>,
}

impl MediaPreparation {
    pub(super) fn begin_current(&mut self) -> Arc<AtomicBool> {
        remember(&mut self.current)
    }

    pub(super) fn begin_drop(&mut self) -> Arc<AtomicBool> {
        cancel(&self.drop);
        remember(&mut self.drop)
    }

    pub(super) fn separate(&mut self) -> Arc<AtomicBool> {
        // Separate opens share their originating window's lifetime, even when
        // the current item changes or another separate open starts.
        self.separate.get_or_insert_with(Arc::default).clone()
    }

    pub(super) fn cancel_current(&self) {
        cancel(&self.current);
        cancel(&self.drop);
    }

    pub(super) fn retire(&mut self) {
        self.cancel_current();
        if let Some(cancelled) = self.separate.take() {
            // A parked window can be reused. Late completions retain this token.
            cancelled.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for MediaPreparation {
    fn drop(&mut self) {
        self.retire();
    }
}

fn remember(slot: &mut Weak<AtomicBool>) -> Arc<AtomicBool> {
    let cancelled = Arc::default();
    *slot = Arc::downgrade(&cancelled);
    cancelled
}

fn cancel(slot: &Weak<AtomicBool>) {
    if let Some(cancelled) = slot.upgrade() {
        cancelled.store(true, Ordering::Relaxed);
    }
}
