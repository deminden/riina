//! Playlist metadata caches share a notification route to visible players.

pub(crate) mod media;
pub(crate) mod resume;
pub(crate) mod series;

use riina_core::sync::lock;
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

type Listener = Arc<dyn Fn() + Send + Sync>;
static LISTENERS: Mutex<BTreeMap<u64, Listener>> = Mutex::new(BTreeMap::new());

pub(crate) struct Subscription(u64);

pub(crate) fn subscribe(listener: impl Fn() + Send + Sync + 'static) -> Subscription {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    lock(&LISTENERS).insert(id, Arc::new(listener));
    Subscription(id)
}

impl Drop for Subscription {
    fn drop(&mut self) {
        lock(&LISTENERS).remove(&self.0);
    }
}

fn notify_listeners() {
    let listeners: Vec<_> = lock(&LISTENERS).values().cloned().collect();
    for listener in listeners {
        listener();
    }
}
