//! Read back confirmed desktop window properties after the pending writes settle.

use super::{
    Command, EventRef, Handle, MpvPropertyFormat, Operation, ReplyKind, WorkerState,
    property_writes, writes_property,
};
use crate::{ffi::event_id, pending::WindowProperty, record_notice};
use riina_core::NoticeSeverity;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct WindowWrites {
    pub(super) desktop: property_writes::Writes,
    client: BTreeSet<u64>,
    refresh: bool,
}

impl WindowWrites {
    fn due(&self, settled: u64) -> Option<u64> {
        if !self.client.is_empty() {
            return None;
        }
        self.desktop.due_or_refresh(settled, self.refresh)
    }
}

impl WindowProperty {
    const ALL: [Self; 2] = [Self::Fullscreen, Self::Scale];

    pub(super) fn for_command(command: &Command) -> Option<(Self, u64)> {
        match command {
            Command::SetWindowFullscreen { revision, .. } => Some((Self::Fullscreen, *revision)),
            Command::SetWindowScale { revision, .. } => Some((Self::Scale, *revision)),
            _ => None,
        }
    }

    pub(super) fn for_name(name: &str) -> Option<Self> {
        match name.strip_prefix("options/").unwrap_or(name) {
            "fullscreen" => Some(Self::Fullscreen),
            "window-scale" => Some(Self::Scale),
            _ => None,
        }
    }

    pub(super) fn for_mpv_command(args: &[String]) -> Option<Self> {
        let name = args.get(1)?;
        if writes_property(args, name) {
            Self::for_name(name)
        } else {
            None
        }
    }

    fn read(self) -> Operation {
        let (name, format) = match self {
            Self::Fullscreen => (c"fullscreen", MpvPropertyFormat::Flag),
            Self::Scale => (c"window-scale", MpvPropertyFormat::Number),
        };
        Operation::Read {
            name: name.to_owned(),
            format,
        }
    }
}

impl WorkerState {
    pub(super) fn window_writes(&mut self, property: WindowProperty) -> &mut WindowWrites {
        match property {
            WindowProperty::Fullscreen => &mut self.fullscreen_writes,
            WindowProperty::Scale => &mut self.window_scale_writes,
        }
    }

    pub(super) fn submit_client_window_write(&mut self, property: WindowProperty) {
        let id = self.next_id;
        self.window_writes(property).client.insert(id);
    }

    pub(super) fn finish_client_window_write(&mut self, event: &EventRef<'_>) {
        for property in WindowProperty::ALL {
            let writes = self.window_writes(property);
            if writes.client.remove(&event.userdata()) && !event.failed() {
                // Native observation can coalesce a round trip back to its last
                // reported value. Read after the reply even without an event.
                writes.refresh = true;
            }
        }
    }

    pub(super) fn recover_client_window_writes(&mut self) {
        for property in WindowProperty::ALL {
            let writes = self.window_writes(property);
            writes.client.clear();
            writes.refresh = true;
        }
    }

    pub(super) fn write_window_property(
        &mut self,
        handle: &Handle,
        command: &Command,
        property: WindowProperty,
        revision: u64,
    ) {
        let result = command
            .mpv_args()
            .map_err(|error| error.to_string())
            .and_then(|args| {
                self.issue(handle, &args, ReplyKind::WindowProperty(property, revision))
            });
        if let Err(message) = result {
            self.window_writes(property).desktop.finished(revision);
            record_notice(&mut self.playback, NoticeSeverity::Error, message);
            self.mark_changed();
        }
    }

    pub(super) fn read_settled_window_properties(&mut self, handle: &Handle) {
        for property in WindowProperty::ALL {
            let settled = *self.window_write_settled(property);
            let Some(revision) = self.window_writes(property).due(settled) else {
                continue;
            };
            self.window_writes(property).refresh = false;
            self.next_id += 1;
            let id = self.next_id;
            match handle.request_property(id, &property.read()) {
                Ok(()) => self.window_writes(property).desktop.reading(id, revision),
                Err(error) => {
                    record_notice(&mut self.playback, NoticeSeverity::Error, error.to_string());
                    *self.window_write_settled(property) = revision;
                    self.mark_changed();
                }
            }
        }
    }

    pub(super) fn finish_window_property_read(&mut self, event: &EventRef<'_>) -> bool {
        if event.id() != event_id::GET_PROPERTY_REPLY {
            return false;
        }
        for property in WindowProperty::ALL {
            let Some(revision) = self
                .window_writes(property)
                .desktop
                .replied(event.userdata())
            else {
                continue;
            };
            if let Some(revision) = revision {
                match event.client_reply() {
                    Ok(value) => match property {
                        WindowProperty::Fullscreen => {
                            self.playback.window_fullscreen = value.as_bool()
                        }
                        WindowProperty::Scale => self.playback.window_scale = value.as_f64(),
                    },
                    Err(error) => {
                        record_notice(&mut self.playback, NoticeSeverity::Error, error.to_string());
                    }
                }
                *self.window_write_settled(property) = revision;
                self.mark_changed();
            }
            return true;
        }
        false
    }

    fn window_write_settled(&mut self, property: WindowProperty) -> &mut u64 {
        match property {
            WindowProperty::Fullscreen => &mut self.playback.fullscreen_write_settled,
            WindowProperty::Scale => &mut self.playback.window_scale_write_settled,
        }
    }
}
