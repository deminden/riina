//! Own the URI selection for one Xdnd transfer and serve it to its requestors.
use super::{Atoms, Result};
use crate::platform::x11_property;
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event,
        xproto::{
            AtomEnum, ConnectionExt as _, EventMask, PropMode, SELECTION_NOTIFY_EVENT,
            SelectionNotifyEvent, SelectionRequestEvent, Window,
        },
    },
    wrapper::ConnectionExt as _,
};

const MAX_PAYLOAD: usize = 1024 * 1024;

pub(super) struct Offer {
    pub(super) owner: Window,
    pub(super) time: u32,
    uris: String,
}

impl Offer {
    pub(super) fn claim(
        conn: &impl Connection,
        atoms: &Atoms,
        owner: Window,
        uris: String,
    ) -> Result<Self> {
        if uris.is_empty() || uris.len() > MAX_PAYLOAD {
            return Err("The X11 playlist drag has no data or exceeds the transfer limit".into());
        }
        conn.change_property8(
            PropMode::REPLACE,
            owner,
            atoms.DRAG_CLOCK,
            AtomEnum::INTEGER,
            &[],
        )?
        .check()?;
        let time = loop {
            if let Event::PropertyNotify(event) = conn.wait_for_event()?
                && event.window == owner
                && event.atom == atoms.DRAG_CLOCK
            {
                break event.time;
            }
        };
        conn.set_selection_owner(owner, atoms.XdndSelection, time)?
            .check()?;
        if conn
            .get_selection_owner(atoms.XdndSelection)?
            .reply()?
            .owner
            != owner
        {
            return Err("Could not acquire the X11 drag selection".into());
        }
        Ok(Self { owner, time, uris })
    }

    pub(super) fn reply(
        &self,
        conn: &impl Connection,
        atoms: &Atoms,
        request: SelectionRequestEvent,
    ) -> Result<()> {
        if request.owner != self.owner || request.selection != atoms.XdndSelection {
            return Ok(());
        }
        let property = if request.property == NONE {
            request.target
        } else {
            request.property
        };
        let current =
            request.time == CURRENT_TIME || request.time.wrapping_sub(self.time) < 1 << 31;
        let written = if current && property != NONE {
            self.write(conn, atoms, request, property)
                .unwrap_or_default()
        } else {
            false
        };
        conn.send_event(
            false,
            request.requestor,
            EventMask::NO_EVENT,
            SelectionNotifyEvent {
                response_type: SELECTION_NOTIFY_EVENT,
                sequence: 0,
                time: request.time,
                requestor: request.requestor,
                selection: request.selection,
                target: request.target,
                property: if written { property } else { NONE },
            },
        )?
        .check()?;
        Ok(())
    }

    fn write(
        &self,
        conn: &impl Connection,
        atoms: &Atoms,
        request: SelectionRequestEvent,
        property: u32,
    ) -> Result<bool> {
        if request.target == atoms.TARGETS {
            conn.change_property32(
                PropMode::REPLACE,
                request.requestor,
                property,
                AtomEnum::ATOM,
                &[atoms.TARGETS, atoms.URI_LIST],
            )?
            .check()?;
            return Ok(true);
        }
        if request.target != atoms.URI_LIST {
            return Ok(false);
        }
        x11_property::write_bytes(
            conn,
            request.requestor,
            property,
            atoms.URI_LIST,
            self.uris.as_bytes(),
        )?;
        Ok(true)
    }
}
