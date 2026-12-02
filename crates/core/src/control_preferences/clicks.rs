//! Pair a double-click with its most recent deferred single-click action.

use super::MouseAction;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ClickId(u64);

struct Pending<T> {
    id: ClickId,
    action: MouseAction,
    crossings: u8,
    timer: T,
}

/// Each deferred action owns its host timer. The caller chooses its interval
/// and reports expiry with the corresponding ID.
pub struct DeferredClicks<T> {
    next_id: u64,
    latest: Option<ClickId>,
    pending: Vec<Pending<T>>,
}

impl<T> Default for DeferredClicks<T> {
    fn default() -> Self {
        Self {
            next_id: 0,
            latest: None,
            pending: Vec::new(),
        }
    }
}

impl<T> DeferredClicks<T> {
    pub fn schedule(&mut self, action: MouseAction, timer: T) -> (ClickId, &T) {
        self.next_id = self.next_id.wrapping_add(1);
        let id = ClickId(self.next_id);
        self.latest = Some(id);
        let entry = self.pending.push_mut(Pending {
            id,
            action,
            crossings: 0,
            timer,
        });
        (id, &entry.timer)
    }

    pub fn crossed_pointer_boundary(&mut self) {
        for entry in &mut self.pending {
            entry.crossings = entry.crossings.saturating_add(1);
        }
    }

    pub fn expire(&mut self, id: ClickId) -> Option<MouseAction> {
        let entry = self.remove(id)?;
        // A leave and re-entry revealed the controller after the click.
        (entry.action != MouseAction::HideOsc || entry.crossings < 2).then_some(entry.action)
    }

    pub fn cancel_latest(&mut self) {
        if let Some(id) = self.latest.take() {
            self.remove(id);
        }
    }

    fn remove(&mut self, id: ClickId) -> Option<Pending<T>> {
        let index = self.pending.iter().position(|entry| entry.id == id)?;
        Some(self.pending.swap_remove(index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_click_cancels_only_its_single() {
        let mut clicks = DeferredClicks::default();
        let (first, _) = clicks.schedule(MouseAction::Pause, ());
        let (second, _) = clicks.schedule(MouseAction::ResetSpeed, ());
        clicks.cancel_latest();
        assert_eq!(clicks.expire(second), None);
        assert_eq!(clicks.expire(first), Some(MouseAction::Pause));

        let (first, _) = clicks.schedule(MouseAction::Pause, ());
        let (second, _) = clicks.schedule(MouseAction::ResetSpeed, ());
        assert_eq!(clicks.expire(second), Some(MouseAction::ResetSpeed));
        clicks.cancel_latest();
        assert_eq!(clicks.expire(first), Some(MouseAction::Pause));
    }

    #[test]
    fn reentry_retires_deferred_hide_but_preserves_playback_actions() {
        let mut clicks = DeferredClicks::default();
        let (hide, _) = clicks.schedule(MouseAction::HideOsc, ());
        clicks.crossed_pointer_boundary();
        assert_eq!(clicks.expire(hide), Some(MouseAction::HideOsc));

        let (hide, _) = clicks.schedule(MouseAction::HideOsc, ());
        let (pause, _) = clicks.schedule(MouseAction::Pause, ());
        clicks.crossed_pointer_boundary();
        clicks.crossed_pointer_boundary();
        assert_eq!(clicks.expire(hide), None);
        assert_eq!(clicks.expire(pause), Some(MouseAction::Pause));
        assert_eq!(clicks.expire(pause), None);
    }
}
