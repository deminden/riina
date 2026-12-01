//! Engine changes for an individual cache preference edit.
use super::{Cache, MAX_CACHE_BUFFER_KIB, MAX_CACHE_PREFETCH_SECS, MAX_CACHE_WAIT_SECS};
use crate::PreferenceError;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LiveCache {
    pub enabled: Option<bool>,
    pub pause_initial: Option<bool>,
    pub pause_wait_secs: Option<f64>,
    pub prefetch_secs: Option<u64>,
    pub buffer_size_kib: Option<u64>,
}

impl LiveCache {
    pub fn all(cache: &Cache) -> Self {
        Self {
            enabled: Some(cache.enabled),
            pause_initial: Some(cache.pause_initial),
            pause_wait_secs: Some(cache.pause_wait_secs),
            prefetch_secs: Some(cache.prefetch_secs),
            buffer_size_kib: Some(cache.buffer_size_kib),
        }
    }

    pub fn between(previous: &Cache, current: &Cache) -> Self {
        Self {
            enabled: changed(previous.enabled, current.enabled),
            pause_initial: changed(previous.pause_initial, current.pause_initial),
            pause_wait_secs: changed(previous.pause_wait_secs, current.pause_wait_secs),
            prefetch_secs: changed(previous.prefetch_secs, current.prefetch_secs),
            buffer_size_kib: changed(previous.buffer_size_kib, current.buffer_size_kib),
        }
    }

    pub fn adopt(self, cache: &mut Cache) {
        cache.enabled = self.enabled.unwrap_or(cache.enabled);
        cache.pause_initial = self.pause_initial.unwrap_or(cache.pause_initial);
        cache.pause_wait_secs = self.pause_wait_secs.unwrap_or(cache.pause_wait_secs);
        cache.prefetch_secs = self.prefetch_secs.unwrap_or(cache.prefetch_secs);
        cache.buffer_size_kib = self.buffer_size_kib.unwrap_or(cache.buffer_size_kib);
    }

    /// Keep a newer value for each option when several edits are waiting to be sent.
    pub fn append(&mut self, newer: Self) {
        self.enabled = newer.enabled.or(self.enabled);
        self.pause_initial = newer.pause_initial.or(self.pause_initial);
        self.pause_wait_secs = newer.pause_wait_secs.or(self.pause_wait_secs);
        self.prefetch_secs = newer.prefetch_secs.or(self.prefetch_secs);
        self.buffer_size_kib = newer.buffer_size_kib.or(self.buffer_size_kib);
    }

    /// An editor may already have sent some of the pending options itself.
    pub fn unsent(self, sent: Self) -> Self {
        Self {
            enabled: unsent(self.enabled, sent.enabled),
            pause_initial: unsent(self.pause_initial, sent.pause_initial),
            pause_wait_secs: unsent(self.pause_wait_secs, sent.pause_wait_secs),
            prefetch_secs: unsent(self.prefetch_secs, sent.prefetch_secs),
            buffer_size_kib: unsent(self.buffer_size_kib, sent.buffer_size_kib),
        }
    }

    pub fn validate(self) -> Result<(), PreferenceError> {
        if self
            .pause_wait_secs
            .is_some_and(|value| !(0.0..=MAX_CACHE_WAIT_SECS).contains(&value))
        {
            return Err(PreferenceError::new(
                "network_cache",
                "Buffer-before-start duration is out of range",
            ));
        }
        if self
            .prefetch_secs
            .is_some_and(|value| value > MAX_CACHE_PREFETCH_SECS)
        {
            return Err(PreferenceError::new(
                "network_cache",
                "Prefetch duration is out of range",
            ));
        }
        if self
            .buffer_size_kib
            .is_some_and(|value| value > MAX_CACHE_BUFFER_KIB)
        {
            return Err(PreferenceError::new(
                "network_cache",
                "Cache buffer size is out of range",
            ));
        }
        Ok(())
    }

    pub(super) fn engine_options(self) -> Result<Vec<(String, String)>, PreferenceError> {
        self.validate()?;
        let flag = |value| String::from(if value { "yes" } else { "no" });
        Ok([
            ("cache", self.enabled.map(flag)),
            ("cache-pause-initial", self.pause_initial.map(flag)),
            (
                "cache-pause-wait",
                self.pause_wait_secs.map(|value| value.to_string()),
            ),
            (
                "cache-secs",
                self.prefetch_secs.map(|value| value.to_string()),
            ),
            (
                "demuxer-max-bytes",
                self.buffer_size_kib.map(|value| format!("{value}KiB")),
            ),
        ]
        .into_iter()
        .filter_map(|(name, value)| value.map(|value| (name.into(), value)))
        .collect())
    }

    pub(crate) fn commands(self) -> Result<Vec<Vec<String>>, PreferenceError> {
        Ok(self
            .engine_options()?
            .into_iter()
            .map(|(name, value)| vec!["set".into(), name, value])
            .collect())
    }
}

fn changed<T: Copy + PartialEq>(previous: T, current: T) -> Option<T> {
    (previous != current).then_some(current)
}

fn unsent<T>(pending: Option<T>, sent: Option<T>) -> Option<T> {
    if sent.is_none() { pending } else { None }
}
