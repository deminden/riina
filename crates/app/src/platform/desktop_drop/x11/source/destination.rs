//! Locate the Xdnd receiver below the cursor and validate its advertised proxy.
use super::{Atoms, Point, Result, VERSION};
use x11rb::{
    NONE,
    connection::Connection,
    errors::ReplyError,
    protocol::{
        ErrorKind,
        xproto::{Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, Window},
    },
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Destination {
    pub(super) window: Window,
    receiver: Window,
    pub(super) version: u32,
}

impl Destination {
    pub(super) fn find(
        conn: &impl Connection,
        atoms: &Atoms,
        root: Window,
        mut window: Window,
        (x, y): Point,
    ) -> Result<Option<Self>> {
        let mut candidate = None;
        // A window manager can reparent the client into a decoration frame.
        // Prefer a drop-aware descendant under the pointer over its parent.
        while window != NONE {
            let Some(point) =
                ignore_closed(conn.translate_coordinates(root, window, x, y)?.reply())?
            else {
                break;
            };
            if !point.same_screen {
                break;
            }
            if let Some(target) = Self::at_window(conn, atoms, window)? {
                candidate = Some(target);
            }
            window = point.child;
        }
        Ok(candidate)
    }

    fn at_window(conn: &impl Connection, atoms: &Atoms, window: Window) -> Result<Option<Self>> {
        let proxy = property(conn, window, atoms.XdndProxy, AtomEnum::WINDOW)?;
        let receiver = match proxy {
            Some(proxy) if proxy != NONE => {
                if property(conn, proxy, atoms.XdndProxy, AtomEnum::WINDOW)? == Some(proxy) {
                    proxy
                } else {
                    window
                }
            }
            _ => window,
        };
        Ok(property(conn, receiver, atoms.XdndAware, AtomEnum::ATOM)?
            .filter(|&version| version >= 3)
            .map(|version| Self {
                window,
                receiver,
                version: version.min(VERSION),
            }))
    }

    pub(super) fn send(self, conn: &impl Connection, kind: Atom, data: [u32; 5]) -> Result<bool> {
        let message = ClientMessageEvent::new(32, self.window, kind, data);
        let result = conn
            .send_event(false, self.receiver, EventMask::NO_EVENT, message)?
            .check();
        Ok(ignore_closed(result)?.is_some())
    }
}

fn property(
    conn: &impl Connection,
    window: Window,
    name: Atom,
    kind: AtomEnum,
) -> Result<Option<u32>> {
    Ok(
        ignore_closed(conn.get_property(false, window, name, kind, 0, 1)?.reply())?
            .and_then(|value| value.value32()?.next()),
    )
}

fn ignore_closed<T>(reply: std::result::Result<T, ReplyError>) -> Result<Option<T>> {
    match reply {
        Ok(value) => Ok(Some(value)),
        Err(ReplyError::X11Error(error)) if error.error_kind == ErrorKind::Window => Ok(None),
        Err(error) => Err(error.into()),
    }
}
