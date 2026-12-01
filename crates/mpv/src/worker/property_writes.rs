//! Read back native properties after every outstanding application write settles.

use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Writes {
    pending: BTreeSet<u64>,
    latest: u64,
    read: Option<(u64, u64)>,
}

impl Writes {
    pub(super) fn received(&mut self, revision: u64) {
        self.latest = revision;
        self.pending.insert(revision);
    }

    pub(super) fn finished(&mut self, revision: u64) {
        self.pending.remove(&revision);
    }

    pub(super) fn due(&self, settled: u64) -> Option<u64> {
        self.due_or_refresh(settled, false)
    }

    pub(super) fn due_or_refresh(&self, settled: u64, refresh: bool) -> Option<u64> {
        (self.pending.is_empty() && self.read.is_none() && (refresh || self.latest > settled))
            .then_some(self.latest)
    }

    pub(super) fn reading(&mut self, reply_id: u64, revision: u64) {
        self.read = Some((reply_id, revision));
    }

    /// An older read still needs consuming when a more recent write is queued.
    pub(super) fn replied(&mut self, reply_id: u64) -> Option<Option<u64>> {
        let (_, revision) = self.read.filter(|(id, _)| *id == reply_id)?;
        self.read = None;
        Some((revision == self.latest).then_some(revision))
    }
}
