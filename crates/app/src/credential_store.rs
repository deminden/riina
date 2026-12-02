//! Create entries in the platform's credential store on demand.

#[cfg(not(target_os = "linux"))]
pub(crate) use keyring::{Entry, Error};
#[cfg(target_os = "linux")]
pub(crate) use keyring_core::{Entry, Error};

#[cfg(not(target_os = "linux"))]
pub(crate) fn entry(service: &str, account: &str) -> Result<Entry, Error> {
    Entry::new(service, account)
}

#[cfg(target_os = "linux")]
pub(crate) fn entry(service: &str, account: &str) -> Result<Entry, Error> {
    // The session service may start after the player. Open a session for this
    // request so a failed startup or a daemon restart cannot poison later uses.
    let store: std::sync::Arc<keyring_core::CredentialStore> =
        zbus_secret_service_keyring_store::Store::new()?;
    Entry::new_in_store(&store, service, account)
}
