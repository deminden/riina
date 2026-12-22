//! Validated local paths and, on Linux, the launcher's one-use compositor token.
use serde::{Deserialize, Serialize};
use std::{ffi::OsString, io, path::Path};

#[cfg(target_os = "linux")]
const ACTIVATION_ENV: &str = "XDG_ACTIVATION_TOKEN";
#[cfg(target_os = "linux")]
const MAX_TOKEN_BYTES: usize = 4096;

#[cfg(target_os = "linux")]
#[derive(Deserialize, Serialize)]
pub(crate) struct DesktopToken(String);

#[cfg(target_os = "linux")]
impl DesktopToken {
    fn valid(&self) -> bool {
        !self.0.is_empty() && self.0.len() <= MAX_TOKEN_BYTES && !self.0.contains('\0')
    }

    pub(crate) fn into_string(self) -> String {
        self.0
    }
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Documents {
    /// Absolute paths. On Windows an empty list asks the running application to
    /// come forward, as a second launch without files does.
    pub(crate) paths: Vec<String>,
    #[cfg(target_os = "linux")]
    pub(crate) activation: Option<DesktopToken>,
}

impl Documents {
    #[cfg(target_os = "linux")]
    pub(super) fn from_arguments(
        args: impl Iterator<Item = OsString>,
    ) -> Result<Option<Self>, String> {
        let paths = args
            .map(|path| {
                path.into_string()
                    .map_err(|_| "A selected filename is not valid Unicode")
            })
            .collect::<Result<Vec<_>, _>>()?;
        if paths.is_empty() {
            return Ok(None);
        }
        let documents = Self {
            paths,
            activation: None,
        };
        documents.validate().map_err(|error| error.to_string())?;
        Ok(Some(documents))
    }

    /// Read a plain launch: the files Explorer, the Jump List or a shortcut
    /// passes, or nothing. Switches and network addresses start a new process.
    #[cfg(windows)]
    pub(super) fn from_launch(args: &[OsString]) -> Option<Self> {
        let paths = args
            .iter()
            .map(|argument| {
                let text = argument.to_str()?;
                if text.is_empty() || text.starts_with('-') || text.contains("://") {
                    return None;
                }
                std::path::absolute(text)
                    .ok()?
                    .into_os_string()
                    .into_string()
                    .ok()
            })
            .collect::<Option<Vec<_>>>()?;
        let documents = Self { paths };
        documents.validate().is_ok().then_some(documents)
    }

    /// Call while startup still has exclusive access to the environment.
    #[cfg(target_os = "linux")]
    pub(crate) unsafe fn inherit_activation(&mut self) {
        let token = std::env::var(ACTIVATION_ENV).ok().map(DesktopToken);
        // SAFETY: the single-threaded startup caller owns the environment.
        unsafe { std::env::remove_var(ACTIVATION_ENV) };
        self.activation = token.filter(DesktopToken::valid);
    }

    pub(super) fn validate(&self) -> io::Result<()> {
        if (self.paths.is_empty() && !cfg!(windows))
            || !self
                .paths
                .iter()
                .all(|path| Path::new(path).is_absolute() && !path.contains('\0'))
        {
            return Err(super::invalid_packet(
                "Desktop file selections need absolute local paths",
            ));
        }
        #[cfg(target_os = "linux")]
        if self.activation.as_ref().is_some_and(|token| !token.valid()) {
            return Err(super::invalid_packet("Invalid desktop activation token"));
        }
        Ok(())
    }
}
