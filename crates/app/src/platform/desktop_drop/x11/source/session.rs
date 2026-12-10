//! Sample the origin's implicit pointer grab and drive the Xdnd handshake.
use super::{
    Atoms, Point, Result,
    destination::Destination,
    negotiation::{Negotiation, Readiness},
    offer::Offer,
};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xproto::{
            ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux, EventMask, KeyButMask,
            Window, WindowClass,
        },
    },
    rust_connection::RustConnection,
};

const MOTION_INTERVAL: Duration = Duration::from_millis(16);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(4);

pub(super) struct Session {
    conn: RustConnection,
    atoms: Atoms,
    root: Window,
    origin: Window,
    pub(super) offer: Offer,
}

struct Release {
    point: Point,
    destination: Option<Destination>,
    at: Instant,
    dropping: bool,
}

impl Session {
    pub(super) fn prepare(origin: Window, uris: String) -> Result<Option<Self>> {
        let (conn, _) = x11rb::connect(None)?;
        let root = conn.get_geometry(origin)?.reply()?.root;
        let pointer = conn.query_pointer(root)?.reply()?;
        if !pointer.same_screen || !pointer.mask.contains(KeyButMask::BUTTON1) {
            return Ok(None);
        }
        let atoms = Atoms::new(&conn)?.reply()?;
        let owner = conn.generate_id()?;
        conn.create_window(
            0,
            owner,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )?
        .check()?;
        conn.change_window_attributes(
            origin,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
        )?
        .check()?;
        let offer = Offer::claim(&conn, &atoms, owner, uris)?;
        Ok(Some(Self {
            conn,
            atoms,
            root,
            origin,
            offer,
        }))
    }

    pub(super) fn run(self, cancel: &AtomicBool) -> Result<()> {
        let mut drag = Negotiation::new(self.offer.owner, self.offer.time);
        let result = self.track(&mut drag, cancel);
        // Leaving informs the last target; the drag's own result decides.
        let _ = drag.leave(&self.conn, &self.atoms);
        result
    }

    fn track(&self, drag: &mut Negotiation, cancel: &AtomicBool) -> Result<()> {
        let mut released: Option<Release> = None;
        let mut previous = None;
        while !cancel.load(Ordering::Acquire) {
            if self.check_events(drag)? {
                break;
            }
            if let Some(release) = released.as_mut() {
                if release.at.elapsed() >= RESPONSE_TIMEOUT {
                    break;
                }
                if !release.dropping {
                    drag.position(&self.conn, &self.atoms, release.destination, release.point)?;
                    match drag.readiness(release.point) {
                        Readiness::Waiting => {}
                        Readiness::Rejected => break,
                        Readiness::Accepted => {
                            if !drag.accept(&self.conn, &self.atoms, release.point)? {
                                break;
                            }
                            release.dropping = true;
                            release.at = Instant::now();
                        }
                    }
                }
            } else {
                let pointer = self.conn.query_pointer(self.root)?.reply()?;
                if !pointer.same_screen {
                    break;
                }
                let point = (pointer.root_x, pointer.root_y);
                let held = pointer.mask.contains(KeyButMask::BUTTON1);
                let location = (pointer.child, point);
                let now = Instant::now();
                let destination = match previous {
                    Some((old, found, found_at))
                        if held
                            && old == location
                            && now.duration_since(found_at) < Duration::from_millis(250) =>
                    {
                        found
                    }
                    _ => {
                        let found = Destination::find(
                            &self.conn,
                            &self.atoms,
                            self.root,
                            pointer.child,
                            point,
                        )?;
                        previous = Some((location, found, now));
                        found
                    }
                };
                drag.position(&self.conn, &self.atoms, destination, point)?;
                if !held {
                    released = Some(Release {
                        point,
                        destination,
                        at: now,
                        dropping: false,
                    });
                }
            }
            std::thread::sleep(MOTION_INTERVAL);
        }
        Ok(())
    }

    fn check_events(&self, drag: &mut Negotiation) -> Result<bool> {
        while let Some(event) = self.conn.poll_for_event()? {
            match event {
                Event::SelectionRequest(request) => {
                    self.offer.reply(&self.conn, &self.atoms, request)?
                }
                Event::SelectionClear(event) if event.selection == self.atoms.XdndSelection => {
                    return Ok(true);
                }
                Event::DestroyNotify(event) if event.window == self.origin => return Ok(true),
                Event::ClientMessage(event) if drag.event(&self.atoms, event).is_some() => {
                    return Ok(true);
                }
                _ => {}
            }
        }
        Ok(false)
    }
}
