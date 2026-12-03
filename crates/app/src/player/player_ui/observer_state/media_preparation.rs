//! Keep preparation and the opening reference scoped to the owning player.
use super::{OBSERVERS, ObserverId};
use riina_core::{Phase, Playback, sync::lock};
use riina_mpv::{StreamAttempt, StreamStatus};
use std::sync::{
    Arc, Weak,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub(super) struct MediaPreparation {
    current: Weak<AtomicBool>,
    drop: Weak<AtomicBool>,
    separate: Option<Arc<AtomicBool>>,
    opening: Option<Opening>,
}

struct Opening {
    reference: String,
    dispatched: Option<Dispatch>,
}

struct Dispatch {
    previous_generation: u64,
    stream: Option<StreamAttempt>,
}

impl ObserverId {
    pub(in crate::player) fn prepare_open(self, reference: Option<&str>) {
        OBSERVERS.with(|observers| {
            if let Some(observer) = observers.borrow_mut().get_mut(&self.0) {
                observer.preparation.opening = reference
                    .filter(|reference| !reference.is_empty() && !reference.contains('\0'))
                    .map(|reference| Opening {
                        reference: reference.to_owned(),
                        dispatched: None,
                    });
            }
        });
    }

    pub(in crate::player) fn dispatch_open(self, reference: &str, stream: Option<StreamAttempt>) {
        OBSERVERS.with(|observers| {
            let mut observers = observers.borrow_mut();
            let Some(observer) = observers.get_mut(&self.0) else {
                return;
            };
            let previous_generation = observer
                .idle_close
                .as_ref()
                .map_or(0, |close| lock(&close.latest).generation);
            observer.preparation.opening = Some(Opening {
                reference: reference.to_owned(),
                dispatched: Some(Dispatch {
                    previous_generation,
                    stream,
                }),
            });
        });
    }

    pub(in crate::player) fn opening_reference(self) -> Option<String> {
        OBSERVERS.with(|observers| {
            let observers = observers.borrow();
            let opening = observers.get(&self.0)?.preparation.opening.as_ref()?;
            if opening
                .dispatched
                .as_ref()
                .and_then(|dispatch| dispatch.stream.as_ref())
                .is_some_and(|stream| {
                    matches!(
                        stream.status(),
                        StreamStatus::Failed | StreamStatus::Cancelled
                    )
                })
            {
                return None;
            }
            Some(opening.reference.clone())
        })
    }

    pub(in crate::player::player_ui) fn observe_open(self, playback: &Playback) {
        OBSERVERS.with(|observers| {
            if let Some(observer) = observers.borrow_mut().get_mut(&self.0) {
                observer.preparation.observe_open(playback);
            }
        });
    }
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

    pub(super) fn clear_opening(&mut self) {
        self.opening = None;
    }

    fn observe_open(&mut self, playback: &Playback) {
        let Some(dispatch) = self
            .opening
            .as_ref()
            .and_then(|opening| opening.dispatched.as_ref())
        else {
            return;
        };
        if playback.generation != dispatch.previous_generation
            && (matches!(playback.phase, Phase::Stopped | Phase::Failed)
                || playback.phase.has_loaded_file()
                    && playback.playlist.iter().any(|entry| entry.playing))
        {
            self.clear_opening();
        }
    }

    pub(super) fn retire(&mut self) {
        self.cancel_current();
        self.clear_opening();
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
