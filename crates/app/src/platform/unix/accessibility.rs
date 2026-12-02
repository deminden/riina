//! Follow the desktop's XDG accessibility settings off the UI thread.

use crate::background::CancellableTask;
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const APPEARANCE_NAMESPACE: &str = "org.freedesktop.appearance";
const REDUCED_MOTION_KEY: &str = "reduced-motion";
const CONTRAST_KEY: &str = "contrast";
const PORTAL_DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_INTERFACE: &str = "org.freedesktop.portal.Settings";

static REDUCED_MOTION: AtomicBool = AtomicBool::new(false);
static HIGH_CONTRAST: AtomicBool = AtomicBool::new(false);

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

async fn watch_settings() {
    loop {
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
    let _ = read_appearance(&proxy).await;

    loop {
        tokio::select! {
            biased;
            owner = owners.next() => match owner {
                Some(Some(_)) => {
                    // Retire queued updates from the old service before reading
                    // its replacement. Keep the last settings while disconnected.
                    signals = subscribe().await?;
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
        && let Some(flag) = accessibility_flag(&key)
        && let Ok(value) = value.downcast_ref::<u32>()
    {
        flag.store(value == 1, Ordering::Relaxed);
    }
}

async fn read_appearance(proxy: &zbus::Proxy<'_>) -> Result<(), zbus::Error> {
    use std::collections::HashMap;
    type Settings = HashMap<String, HashMap<String, zbus::OwnedVariant>>;

    let namespaces = [APPEARANCE_NAMESPACE];
    let settings: Settings = proxy.call("ReadAll", &(&namespaces[..],)).await?;
    let appearance = settings.get(APPEARANCE_NAMESPACE);
    for (key, flag) in [
        (REDUCED_MOTION_KEY, &REDUCED_MOTION),
        (CONTRAST_KEY, &HIGH_CONTRAST),
    ] {
        let enabled = appearance
            .and_then(|values| values.get(key))
            .is_some_and(|value| value.downcast_ref::<u32>().is_ok_and(|value| value == 1));
        flag.store(enabled, Ordering::Relaxed);
    }
    Ok(())
}

fn accessibility_flag(key: &str) -> Option<&'static AtomicBool> {
    match key {
        REDUCED_MOTION_KEY => Some(&REDUCED_MOTION),
        CONTRAST_KEY => Some(&HIGH_CONTRAST),
        _ => None,
    }
}
