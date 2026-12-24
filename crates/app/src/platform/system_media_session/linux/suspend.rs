//! Follow logind suspend notifications independently of the desktop media endpoint.
use crate::background::CancellableTask;
use futures_util::StreamExt;
use zbus::{Connection, Proxy};

pub(super) fn start(deliver: impl Fn() + Send + 'static) -> std::io::Result<CancellableTask> {
    super::watch_bus("riina-logind", observe(deliver), |error| {
        crate::diagnostics::log_args(
            crate::diagnostics::Level::Debug,
            "playback-power",
            format_args!("Could not observe Linux sleep notifications: {error}"),
        );
    })
}

async fn observe(deliver: impl Fn()) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let manager = Proxy::new(
        &bus,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await?;
    let mut events = manager.receive_signal("PrepareForSleep").await?;
    while let Some(event) = events.next().await {
        if matches!(event.body().deserialize::<(bool,)>(), Ok((true,))) {
            deliver();
        }
    }
    Ok(())
}
