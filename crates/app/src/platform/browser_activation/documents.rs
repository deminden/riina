//! Validated local paths and the launcher's one-use compositor token.
use serde::{Deserialize, Serialize};
use std::{ffi::OsString, io, path::Path};

const ACTIVATION_ENV: &str = "XDG_ACTIVATION_TOKEN";
const MAX_TOKEN_BYTES: usize = 4096;

#[derive(Deserialize, Serialize)]
pub(crate) struct DesktopToken(String);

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
    pub(crate) paths: Vec<String>,
    pub(crate) activation: Option<DesktopToken>,
}

impl Documents {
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

    /// Call while startup still has exclusive access to the environment.
    pub(crate) unsafe fn inherit_activation(&mut self) {
        let token = std::env::var(ACTIVATION_ENV).ok().map(DesktopToken);
        // SAFETY: the single-threaded startup caller owns the environment.
        unsafe { std::env::remove_var(ACTIVATION_ENV) };
        self.activation = token.filter(DesktopToken::valid);
    }

    pub(super) fn validate(&self) -> io::Result<()> {
        if self.paths.is_empty()
            || !self
                .paths
                .iter()
                .all(|path| Path::new(path).is_absolute() && !path.contains('\0'))
        {
            return Err(super::invalid_packet(
                "Desktop file selections need absolute local paths",
            ));
        }
        if self.activation.as_ref().is_some_and(|token| !token.valid()) {
            return Err(super::invalid_packet("Invalid desktop activation token"));
        }
        Ok(())
    }
}
