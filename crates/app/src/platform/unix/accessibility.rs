//! Follow the desktop's XDG appearance settings off the UI thread.

use crate::background::CancellableTask;
use std::{
    io,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    time::Duration,
};

const APPEARANCE_NAMESPACE: &str = "org.freedesktop.appearance";
const REDUCED_MOTION_KEY: &str = "reduced-motion";
const CONTRAST_KEY: &str = "contrast";
const COLOR_SCHEME_KEY: &str = "color-scheme";
const APPEARANCE_KEYS: [&str; 3] = [REDUCED_MOTION_KEY, CONTRAST_KEY, COLOR_SCHEME_KEY];
const PORTAL_DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_INTERFACE: &str = "org.freedesktop.portal.Settings";

static REDUCED_MOTION: AtomicBool = AtomicBool::new(false);
static HIGH_CONTRAST: AtomicBool = AtomicBool::new(false);
static COLOR_SCHEME: AtomicU32 = AtomicU32::new(0);

pub(in crate::platform) fn observe() -> io::Result<CancellableTask> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    CancellableTask::spawn("riina-xdg-accessibility", move |stop| {
        runtime.block_on(async {
            tokio::select! {
                biased;
                _ = stop => {}
                _ = watch_settings() => {}
            }
        });
    })
}

pub(crate) fn system_reduce_motion_enabled() -> bool {
    REDUCED_MOTION.load(Ordering::Relaxed)
}

pub(in crate::platform) fn system_high_contrast_enabled() -> bool {
    HIGH_CONTRAST.load(Ordering::Relaxed)
}

pub(in crate::platform) fn system_dark_preference() -> Option<bool> {
    match COLOR_SCHEME.load(Ordering::Relaxed) {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

async fn watch_settings() {
    loop {
        // A desktop without the settings portal keeps the defaults.
        let _ = watch_portal().await;
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

async fn watch_portal() -> Result<(), zbus::Error> {
    use futures_util::StreamExt;
    use zbus::{Connection, Proxy};

    let connection = Connection::session().await?;
    let proxy = Proxy::new(
        &connection,
        PORTAL_DESTINATION,
        PORTAL_PATH,
        PORTAL_INTERFACE,
    )
    .await?;
    let mut owners = proxy.receive_owner_changed().await?;
    let appearance_filter = [(0, APPEARANCE_NAMESPACE)];
    let subscribe = || proxy.receive_signal_with_args("SettingChanged", &appearance_filter);
    // Subscribe first so a system change cannot land between the initial read
    // and installing the live update stream.
    let mut signals = subscribe().await?;
    // A desktop without the settings portal keeps the defaults.
    let _ = read_appearance(&proxy).await;

    loop {
        tokio::select! {
            biased;
            owner = owners.next() => match owner {
                Some(Some(_)) => {
                    // Retire queued updates from the old service before reading
                    // its replacement. Keep the last settings while disconnected.
                    signals = subscribe().await?;
                    // A desktop without the settings portal keeps the defaults.
                    let _ = read_appearance(&proxy).await;
                }
                Some(None) => {}
                None => break,
            },
            change = signals.next() => match change {
                Some(change) => apply_setting_change(&change),
                None => break,
            }
        }
    }
    Ok(())
}

fn apply_setting_change(message: &zbus::Message) {
    let Ok((namespace, key, value)) = message
        .body()
        .deserialize::<(String, String, zbus::OwnedVariant)>()
    else {
        return;
    };
    if namespace == APPEARANCE_NAMESPACE
        && let Ok(value) = value.downcast_ref::<u32>()
    {
        apply_setting(&key, value);
    }
}

async fn read_appearance(proxy: &zbus::Proxy<'_>) -> Result<(), zbus::Error> {
    use std::collections::HashMap;
    type Settings = HashMap<String, HashMap<String, zbus::OwnedVariant>>;

    let namespaces = [APPEARANCE_NAMESPACE];
    let settings: Settings = proxy.call("ReadAll", &(&namespaces[..],)).await?;
    let appearance = settings.get(APPEARANCE_NAMESPACE);
    for key in APPEARANCE_KEYS {
        let value = appearance
            .and_then(|values| values.get(key))
            .and_then(|value| value.downcast_ref::<u32>().ok())
            .unwrap_or_default();
        apply_setting(key, value);
    }
    Ok(())
}

fn apply_setting(key: &str, value: u32) {
    match key {
        REDUCED_MOTION_KEY => REDUCED_MOTION.store(value == 1, Ordering::Relaxed),
        CONTRAST_KEY => HIGH_CONTRAST.store(value == 1, Ordering::Relaxed),
        COLOR_SCHEME_KEY => COLOR_SCHEME.store(value, Ordering::Relaxed),
        _ => {}
    }
}
