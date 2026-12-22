use super::Link;
use crate::background::CoalescedUiCallback;
use riina_core::sync::lock;
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) enum Delivery {
    Link(Link),
    #[cfg(not(target_os = "macos"))]
    Documents(crate::platform::browser_activation::Documents),
}

type Handler = Rc<dyn Fn(Delivery)>;

thread_local! {
    static HANDLER: RefCell<Option<Handler>> = RefCell::default();
}

#[derive(Clone, Default)]
pub(crate) struct Inbox {
    pending: Arc<Mutex<VecDeque<Delivery>>>,
    delivery: CoalescedUiCallback,
    ready: Arc<AtomicBool>,
}

impl Inbox {
    pub(crate) fn push(&self, delivery: Delivery) -> bool {
        {
            let mut pending = lock(&self.pending);
            // Explorer starts one process for each selected file.
            if pending.len() >= 64 {
                return false;
            }
            pending.push_back(delivery);
        }
        if self.ready.load(Ordering::Acquire) {
            self.schedule();
        }
        true
    }

    /// Gather files other launches deliver before this application runs its event
    /// loop. Return once none has arrived for `quiet`. Links stay queued.
    #[cfg(windows)]
    pub(crate) fn gather_documents(&self, quiet: std::time::Duration) -> Vec<String> {
        const STEP: std::time::Duration = std::time::Duration::from_millis(25);
        let mut paths = Vec::new();
        let mut last = std::time::Instant::now();
        while last.elapsed() < quiet {
            std::thread::sleep(STEP);
            let mut pending = lock(&self.pending);
            for delivery in std::mem::take(&mut *pending) {
                match delivery {
                    Delivery::Documents(documents) => {
                        paths.extend(documents.paths);
                        last = std::time::Instant::now();
                    }
                    link @ Delivery::Link(_) => pending.push_back(link),
                }
            }
        }
        paths
    }

    pub(crate) fn register(&self, handler: impl Fn(Delivery) + 'static) -> Registration {
        HANDLER.with(|slot| slot.replace(Some(Rc::new(handler))));
        self.ready.store(true, Ordering::Release);
        self.schedule();
        Registration(self.ready.clone())
    }

    fn schedule(&self) {
        self.delivery.post(|| {
            let pending = self.pending.clone();
            move || {
                if let Some(handler) = HANDLER.with(|slot| slot.borrow().clone()) {
                    let batch = std::mem::take(&mut *lock(&pending));
                    for delivery in batch {
                        handler(delivery);
                    }
                }
            }
        });
    }
}

pub(crate) struct Registration(Arc<AtomicBool>);

impl Drop for Registration {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
        // Fails only while the thread is shutting down, when nothing is left to update.
        let _ = HANDLER.try_with(|slot| slot.replace(None));
    }
}
