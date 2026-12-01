//! Apply only the cache fields changed by a saved Settings edit.
use crate::{NetworkSettingsState, PreferencesWindow};
use riina_core::network_preferences::{Cache, LiveCache};
use slint::ComponentHandle;

pub(crate) struct CacheEdit {
    engine: LiveCache,
    show_buffering_throbber: Option<bool>,
    show_seeking_throbber: Option<bool>,
}

impl CacheEdit {
    pub(crate) fn between(previous: &Cache, current: &Cache) -> Option<Self> {
        (previous != current).then(|| Self {
            engine: LiveCache::between(previous, current),
            show_buffering_throbber: changed(
                previous.show_buffering_throbber,
                current.show_buffering_throbber,
            ),
            show_seeking_throbber: changed(
                previous.show_seeking_throbber,
                current.show_seeking_throbber,
            ),
        })
    }

    pub(crate) fn engine(&self) -> LiveCache {
        self.engine
    }

    pub(crate) fn adopt(&self, cache: &mut Cache) {
        self.engine.adopt(cache);
        cache.show_buffering_throbber = self
            .show_buffering_throbber
            .unwrap_or(cache.show_buffering_throbber);
        cache.show_seeking_throbber = self
            .show_seeking_throbber
            .unwrap_or(cache.show_seeking_throbber);
    }

    pub(crate) fn update_form(&self, window: &PreferencesWindow) {
        let form = window.global::<NetworkSettingsState>();
        if let Some(value) = self.engine.enabled {
            form.set_network_cache_enabled(value);
        }
        if let Some(value) = self.engine.pause_initial {
            form.set_network_cache_pause_initial(value);
        }
        if let Some(value) = self.engine.pause_wait_secs {
            form.set_network_cache_pause_wait_text(value.to_string().into());
        }
        if let Some(value) = self.engine.prefetch_secs {
            form.set_network_cache_prefetch_secs_text(value.to_string().into());
        }
        if let Some(value) = self.engine.buffer_size_kib {
            form.set_network_cache_size_kib_text(value.to_string().into());
        }
        if let Some(value) = self.show_buffering_throbber {
            form.set_network_show_buffering_throbber(value);
        }
        if let Some(value) = self.show_seeking_throbber {
            form.set_network_show_seeking_throbber(value);
        }
    }
}

fn changed<T: Copy + PartialEq>(previous: T, current: T) -> Option<T> {
    (previous != current).then_some(current)
}
