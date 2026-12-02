//! Store subtitle provider credentials in the operating system's secure store.

use crate::credential_store::{self, Entry, Error};

const SERVICE: &str = "com.riina.player";
#[derive(Clone, Copy)]
pub(crate) enum Credential {
    OpenSubtitles,
    Assrt,
}

impl Credential {
    fn account(self) -> &'static str {
        match self {
            Self::OpenSubtitles => "opensubtitles-api-key",
            Self::Assrt => "assrt-token",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::OpenSubtitles => "OpenSubtitles key",
            Self::Assrt => "Assrt token",
        }
    }

    fn entry(self) -> Result<Entry, String> {
        credential_store::entry(SERVICE, self.account())
            .map_err(|error| format!("Could not access the system credential store: {error}"))
    }

    pub(crate) fn resolve(self, cached: String) -> Result<String, String> {
        if cached.trim().is_empty() {
            // The desktop credential service may have started since the player opened.
            self.load_entry(&self.entry()?)
                .map(Option::unwrap_or_default)
        } else {
            Ok(cached)
        }
    }

    fn load_entry(self, entry: &Entry) -> Result<Option<String>, String> {
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(format!(
                "Could not read the {}: {error}",
                self.description()
            )),
        }
    }

    fn store_entry(self, entry: &Entry, secret: &str) -> Result<(), String> {
        let secret = secret.trim();
        let description = self.description();
        if secret.is_empty() {
            match entry.delete_credential() {
                Ok(()) | Err(Error::NoEntry) => Ok(()),
                Err(error) => Err(format!("Could not remove the {description}: {error}")),
            }
        } else {
            entry
                .set_password(secret)
                .map_err(|error| format!("Could not store the {description} securely: {error}"))
        }
    }
}

pub(crate) fn store(secret: &str) -> Result<(), String> {
    Credential::OpenSubtitles.store_entry(&Credential::OpenSubtitles.entry()?, secret)
}

pub(crate) fn store_assrt(secret: &str) -> Result<(), String> {
    Credential::Assrt.store_entry(&Credential::Assrt.entry()?, secret)
}

pub(crate) fn restore_preferences(preferences: &mut riina_core::Preferences) -> Result<(), String> {
    let open_subtitles = Credential::OpenSubtitles
        .resolve(String::new())
        .map(|key| preferences.online_subtitles.api_key = key);
    let assrt = Credential::Assrt
        .resolve(String::new())
        .map(|token| preferences.online_subtitles.assrt_token = token);
    open_subtitles.and(assrt)
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    #[test]
    fn windows_credential_store_persists_and_deletes_a_unique_entry() {
        use super::{Credential, Entry, credential_store};

        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let account = format!("test-{}-{stamp}", std::process::id());
        let entry = credential_store::entry(super::SERVICE, &account).unwrap();
        struct Cleanup(Entry);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = self.0.delete_credential();
            }
        }
        let cleanup = Cleanup(entry);
        for credential in [Credential::OpenSubtitles, Credential::Assrt] {
            credential
                .store_entry(&cleanup.0, "credential-round-trip-test")
                .unwrap();
            assert_eq!(
                credential.load_entry(&cleanup.0).unwrap().as_deref(),
                Some("credential-round-trip-test")
            );
            credential.store_entry(&cleanup.0, "").unwrap();
            assert_eq!(credential.load_entry(&cleanup.0).unwrap(), None);
        }
    }
}
