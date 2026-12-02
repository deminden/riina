//! Serialize Xdnd positions and match acknowledgements with the current receiver.
use super::{Atoms, Point, Result, destination::Destination};
use x11rb::{
    NONE,
    connection::Connection,
    protocol::xproto::{ClientMessageEvent, Window},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Readiness {
    Waiting,
    Rejected,
    Accepted,
}

struct Target {
    destination: Destination,
    pending: Option<Point>,
    answered: Option<(Point, bool)>,
    dropped: bool,
}

pub(super) struct Negotiation {
    owner: Window,
    at: u32,
    current: Option<Target>,
}

impl Negotiation {
    pub(super) fn new(owner: Window, at: u32) -> Self {
        Self {
            owner,
            at,
            current: None,
        }
    }

    pub(super) fn position(
        &mut self,
        conn: &impl Connection,
        atoms: &Atoms,
        destination: Option<Destination>,
        point: Point,
    ) -> Result<()> {
        if self.current.as_ref().is_some_and(|target| target.dropped) {
            return Ok(());
        }
        if self.current.as_ref().map(|target| target.destination) != destination {
            self.leave(conn, atoms)?;
            if let Some(destination) = destination
                && destination.send(
                    conn,
                    atoms.XdndEnter,
                    [
                        self.owner,
                        destination.version << 24,
                        atoms.URI_LIST,
                        NONE,
                        NONE,
                    ],
                )?
            {
                self.current = Some(Target {
                    destination,
                    pending: None,
                    answered: None,
                    dropped: false,
                });
            }
        }
        if let Some(target) = self.current.as_mut()
            && target.pending.is_none()
            && target.answered.is_none_or(|(last, _)| last != point)
        {
            let (x, y) = point;
            let [a, b] = x.to_be_bytes();
            let [c, d] = y.to_be_bytes();
            let packed = u32::from_be_bytes([a, b, c, d]);
            if target.destination.send(
                conn,
                atoms.XdndPosition,
                [self.owner, 0, packed, self.at, atoms.XdndActionCopy],
            )? {
                target.pending = Some(point);
            } else {
                self.current = None;
            }
        }
        Ok(())
    }

    pub(super) fn readiness(&self, point: Point) -> Readiness {
        match self.current.as_ref() {
            Some(target) if target.pending.is_some() => Readiness::Waiting,
            Some(target) => match target.answered {
                Some((last, accepted)) if last == point => {
                    if accepted {
                        Readiness::Accepted
                    } else {
                        Readiness::Rejected
                    }
                }
                _ => Readiness::Waiting,
            },
            None => Readiness::Rejected,
        }
    }

    pub(super) fn accept(
        &mut self,
        conn: &impl Connection,
        atoms: &Atoms,
        point: Point,
    ) -> Result<bool> {
        if self.readiness(point) != Readiness::Accepted {
            return Ok(false);
        }
        let Some(target) = self.current.as_mut().filter(|target| !target.dropped) else {
            return Ok(false);
        };
        target.dropped =
            target
                .destination
                .send(conn, atoms.XdndDrop, [self.owner, 0, self.at, 0, 0])?;
        Ok(target.dropped)
    }

    pub(super) fn event(&mut self, atoms: &Atoms, event: ClientMessageEvent) -> Option<bool> {
        let target = self.current.as_mut()?;
        let data = event.data.as_data32();
        if event.window != self.owner || event.format != 32 || data[0] != target.destination.window
        {
            return None;
        }
        if event.type_ == atoms.XdndStatus
            && !target.dropped
            && let Some(pending) = target.pending.take()
        {
            target.answered = Some((pending, data[1] & 1 != 0 && data[4] == atoms.XdndActionCopy));
        }
        if event.type_ == atoms.XdndFinished && target.dropped {
            let accepted = target.destination.version < 5
                || (data[1] & 1 != 0 && data[2] == atoms.XdndActionCopy);
            self.current = None;
            return Some(accepted);
        }
        None
    }

    pub(super) fn leave(&mut self, conn: &impl Connection, atoms: &Atoms) -> Result<()> {
        if let Some(target) = self.current.take().filter(|target| !target.dropped) {
            target
                .destination
                .send(conn, atoms.XdndLeave, [self.owner, 0, 0, 0, 0])?;
        }
        Ok(())
    }
}
