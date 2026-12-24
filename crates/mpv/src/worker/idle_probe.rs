//! A libmpv client with no media, presentation, or user configuration.

use super::handle::Handle;
use crate::{EngineError, ffi::Api};
use std::path::Path;

pub(super) struct IdleProbe {
    pub(super) handle: Handle,
    #[cfg(windows)]
    _apartment: crate::windows_apartment::Apartment,
}

impl IdleProbe {
    pub(super) fn open(library: &Path) -> Result<Self, EngineError> {
        #[cfg(windows)]
        let apartment = crate::windows_apartment::Apartment::initialize()?;
        let handle = Handle::new(Api::load(library)?)?;
        for (name, value) in [
            (c"config", c"no"),
            (c"load-scripts", c"no"),
            (c"ao", c"null"),
            (c"vo", c"null"),
        ] {
            handle.set_option(name, value)?;
        }
        handle.omit_viewer_features();
        handle.initialize()?;
        Ok(Self {
            handle,
            #[cfg(windows)]
            _apartment: apartment,
        })
    }
}
