//! Keep editable cache values typed at the persistence and engine boundary.
use slint::{ComponentHandle, SharedString};

use super::model::{PreferenceSection, SectionError};
use crate::{NetworkCacheField, NetworkSettingsState, PlayerWindow, PreferencesWindow};
use riina_core::{
    Command, Preferences,
    network_preferences::{
        Cache, MAX_CACHE_BUFFER_KIB, MAX_CACHE_PREFETCH_SECS, MAX_CACHE_WAIT_SECS,
    },
};

impl PreferenceSection for Cache {
    fn get(all: &Preferences) -> Self {
        all.network_cache.clone()
    }

    fn put(self, all: &mut Preferences) {
        all.network_cache = self;
    }

    fn read_window(window: &PreferencesWindow) -> Result<Self, SectionError> {
        current_window(window).map_err(SectionError::from)
    }

    fn write_window(&self, window: &PreferencesWindow) {
        install_window(window, self);
    }

    fn write_player(&self, app: &PlayerWindow) {
        install_player(app, self);
    }

    fn live_commands(&self, previous: &Self) -> Vec<Command> {
        if self.enabled != previous.enabled
            || self.pause_initial != previous.pause_initial
            || self.pause_wait_secs != previous.pause_wait_secs
            || self.prefetch_secs != previous.prefetch_secs
            || self.buffer_size_kib != previous.buffer_size_kib
        {
            vec![Command::NetworkCache(self.clone())]
        } else {
            Vec::new()
        }
    }
}

fn parse_wait(text: &str) -> Result<f64, String> {
    text.trim()
        .parse()
        .map_err(|_| "Buffer-before-start duration must be a number".into())
}

fn parse_whole(text: &str, label: &str) -> Result<u64, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("{label} must be a non-negative whole number"))
}

pub(super) fn connect_steps(window: &PreferencesWindow) {
    let weak = window.as_weak();
    window.on_step_network_cache(move |field, delta| {
        let Some(window) = weak.upgrade() else { return };
        let form = window.global::<NetworkSettingsState>();
        if !form.get_network_cache_enabled() {
            return;
        }
        let adjusted = match field {
            NetworkCacheField::Wait => parse_wait(&form.get_network_cache_pause_wait_text())
                .ok()
                .filter(|value| (0.0..=MAX_CACHE_WAIT_SECS).contains(value))
                .and_then(|current| {
                    let adjusted = (current + f64::from(delta)).clamp(0.0, MAX_CACHE_WAIT_SECS);
                    (adjusted != current).then(|| adjusted.to_string().into())
                }),
            NetworkCacheField::Prefetch => step_whole(
                &form.get_network_cache_prefetch_secs_text(),
                MAX_CACHE_PREFETCH_SECS,
                delta,
            ),
            NetworkCacheField::Size => step_whole(
                &form.get_network_cache_size_kib_text(),
                MAX_CACHE_BUFFER_KIB,
                delta,
            ),
        };
        if let Some(adjusted) = adjusted {
            match field {
                NetworkCacheField::Wait => form.set_network_cache_pause_wait_text(adjusted),
                NetworkCacheField::Prefetch => form.set_network_cache_prefetch_secs_text(adjusted),
                NetworkCacheField::Size => form.set_network_cache_size_kib_text(adjusted),
            }
            window.invoke_settings_changed();
        }
    });
}

fn step_whole(text: &str, max: u64, delta: i32) -> Option<SharedString> {
    let current = text
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|value| *value <= max)?;
    let adjusted = current.saturating_add_signed(i64::from(delta)).min(max);
    (adjusted != current).then(|| adjusted.to_string().into())
}

fn validate(cache: Cache) -> Result<Cache, String> {
    cache.validate().map_err(|error| error.to_string())?;
    Ok(cache)
}

pub(crate) fn current_player(app: &crate::PlayerWindow) -> Result<Cache, String> {
    let player_preferences = app.global::<riina_ui::PlayerPreferences>();
    validate(Cache {
        enabled: player_preferences.get_network_cache_enabled(),
        pause_initial: player_preferences.get_network_cache_pause_initial(),
        pause_wait_secs: parse_wait(
            player_preferences
                .get_network_cache_pause_wait_text()
                .as_str(),
        )?,
        prefetch_secs: parse_whole(
            player_preferences
                .get_network_cache_prefetch_secs_text()
                .as_str(),
            "Prefetch duration",
        )?,
        buffer_size_kib: parse_whole(
            player_preferences
                .get_network_cache_size_kib_text()
                .as_str(),
            "Cache buffer size",
        )?,
        show_buffering_throbber: player_preferences.get_network_show_buffering_throbber(),
        show_seeking_throbber: player_preferences.get_network_show_seeking_throbber(),
    })
}

pub(crate) fn current_window(window: &crate::PreferencesWindow) -> Result<Cache, String> {
    let form = window.global::<NetworkSettingsState>();
    validate(Cache {
        enabled: form.get_network_cache_enabled(),
        pause_initial: form.get_network_cache_pause_initial(),
        pause_wait_secs: parse_wait(form.get_network_cache_pause_wait_text().as_str())?,
        prefetch_secs: parse_whole(
            form.get_network_cache_prefetch_secs_text().as_str(),
            "Prefetch duration",
        )?,
        buffer_size_kib: parse_whole(
            form.get_network_cache_size_kib_text().as_str(),
            "Cache buffer size",
        )?,
        show_buffering_throbber: form.get_network_show_buffering_throbber(),
        show_seeking_throbber: form.get_network_show_seeking_throbber(),
    })
}

pub(crate) fn install_player(app: &crate::PlayerWindow, cache: &Cache) {
    let player_preferences = app.global::<riina_ui::PlayerPreferences>();
    player_preferences.set_network_cache_enabled(cache.enabled);
    player_preferences.set_network_cache_pause_initial(cache.pause_initial);
    player_preferences.set_network_cache_pause_wait_text(cache.pause_wait_secs.to_string().into());
    player_preferences.set_network_cache_prefetch_secs_text(cache.prefetch_secs.to_string().into());
    player_preferences.set_network_cache_size_kib_text(cache.buffer_size_kib.to_string().into());
    player_preferences.set_network_show_buffering_throbber(cache.show_buffering_throbber);
    player_preferences.set_network_show_seeking_throbber(cache.show_seeking_throbber);
}

pub(crate) fn install_window(window: &crate::PreferencesWindow, cache: &Cache) {
    let form = window.global::<NetworkSettingsState>();
    form.set_network_cache_enabled(cache.enabled);
    form.set_network_cache_pause_initial(cache.pause_initial);
    form.set_network_cache_pause_wait_text(cache.pause_wait_secs.to_string().into());
    form.set_network_cache_prefetch_secs_text(cache.prefetch_secs.to_string().into());
    form.set_network_cache_size_kib_text(cache.buffer_size_kib.to_string().into());
    form.set_network_show_buffering_throbber(cache.show_buffering_throbber);
    form.set_network_show_seeking_throbber(cache.show_seeking_throbber);
}

pub(crate) fn apply(
    player: &riina_mpv::CommandSender,
    app: &crate::PlayerWindow,
    previous: &Cache,
    selected: &Cache,
) -> Result<(), String> {
    for command in selected.live_commands(previous) {
        player.send(command)?;
    }
    if selected != previous {
        install_player(app, selected);
    }
    Ok(())
}

pub(crate) fn restore(
    player: &riina_mpv::CommandSender,
    app: &crate::PlayerWindow,
    previous: &Cache,
    selected: &Cache,
) {
    for command in previous.live_commands(selected) {
        if let Err(error) = player.send(command) {
            crate::diagnostics::warn!("Could not restore the playback cache settings: {error}");
        }
    }
    if previous != selected {
        install_player(app, previous);
    }
}

pub(crate) fn refresh_window(window: &crate::PreferencesWindow, app: &crate::PlayerWindow) {
    if let Ok(cache) = current_player(app) {
        install_window(window, &cache);
    }
}
