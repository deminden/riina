//! Read the X11 window manager's current work area for a monitor.
use riina_core::{window_aspect::PixelSize, window_resize::ScreenRect};
use slint::winit_030::winit::{
    raw_window_handle::{HasDisplayHandle, RawDisplayHandle},
    window::Window as NativeWindow,
};
use std::cell::{Cell, RefCell};
use x11rb::{
    connection::Connection,
    protocol::xproto::{Atom, AtomEnum, ConnectionExt, GetPropertyReply, Window},
    rust_connection::RustConnection,
};

pub(in crate::platform) fn for_monitor(
    window: &NativeWindow,
    monitor: ScreenRect,
) -> Option<ScreenRect> {
    let screen = match window.display_handle().ok()?.as_raw() {
        RawDisplayHandle::Xlib(handle) => handle.screen,
        RawDisplayHandle::Xcb(handle) => handle.screen,
        _ => return None,
    };
    let screen = usize::try_from(screen).ok()?;
    thread_local! {
        static READER: RefCell<Option<WorkAreas>> = const { RefCell::new(None) };
    }
    READER.with_borrow_mut(|reader| {
        if reader.is_none() {
            *reader = WorkAreas::connect();
        }
        reader.as_ref()?.for_monitor(screen, monitor)
    })
}

struct WorkAreas {
    connection: RustConnection,
    active_desktop: Atom,
    desktop_area: Atom,
    monitor_areas: Cell<Option<(u32, Atom)>>,
}

impl WorkAreas {
    fn connect() -> Option<Self> {
        let (connection, _) = RustConnection::connect(None).ok()?;
        let desktop = connection
            .intern_atom(false, b"_NET_CURRENT_DESKTOP")
            .ok()?;
        let area = connection.intern_atom(false, b"_NET_WORKAREA").ok()?;
        let (active_desktop, desktop_area) = (desktop.reply().ok()?.atom, area.reply().ok()?.atom);
        Some(Self {
            connection,
            active_desktop,
            desktop_area,
            monitor_areas: Cell::new(None),
        })
    }

    fn for_monitor(&self, screen: usize, monitor: ScreenRect) -> Option<ScreenRect> {
        let root = self.connection.setup().roots.get(screen)?.root;
        let desktop = self
            .cardinal_property(root, self.active_desktop, 0, 1)
            .and_then(|reply| reply.value32()?.next())
            .unwrap_or(0);
        self.monitor_area(root, desktop, monitor).or_else(|| {
            let reply =
                self.cardinal_property(root, self.desktop_area, desktop.checked_mul(4)?, 4)?;
            best_area(monitor, &reply.value32()?.collect::<Vec<_>>())
        })
    }

    fn monitor_area(&self, root: Window, desktop: u32, monitor: ScreenRect) -> Option<ScreenRect> {
        let atom = match self.monitor_areas.get() {
            Some((current, atom)) if current == desktop => atom,
            _ => {
                let name = format!("_GTK_WORKAREAS_D{desktop}");
                let atom = self
                    .connection
                    .intern_atom(false, name.as_bytes())
                    .ok()?
                    .reply()
                    .ok()?
                    .atom;
                self.monitor_areas.set(Some((desktop, atom)));
                atom
            }
        };
        // Per-monitor hints avoid applying a dock's reservation to other outputs.
        let reply = self.cardinal_property(root, atom, 0, 1024)?;
        if reply.bytes_after != 0 {
            return None;
        }
        best_area(monitor, &reply.value32()?.collect::<Vec<_>>())
    }

    fn cardinal_property(
        &self,
        root: Window,
        atom: Atom,
        offset: u32,
        count: u32,
    ) -> Option<GetPropertyReply> {
        let reply = self
            .connection
            .get_property(false, root, atom, AtomEnum::CARDINAL, offset, count)
            .ok()?
            .reply()
            .ok()?;
        (reply.type_ == u32::from(AtomEnum::CARDINAL) && reply.format == 32).then_some(reply)
    }
}

fn best_area(monitor: ScreenRect, values: &[u32]) -> Option<ScreenRect> {
    let (areas, incomplete) = values.as_chunks::<4>();
    if !incomplete.is_empty() {
        return None;
    }
    areas
        .iter()
        .filter_map(|&[x, y, width, height]| {
            intersect(
                monitor,
                ScreenRect {
                    x: x as i32,
                    y: y as i32,
                    size: PixelSize { width, height },
                },
            )
        })
        .max_by_key(|area| u64::from(area.size.width) * u64::from(area.size.height))
}

fn intersect(left: ScreenRect, right: ScreenRect) -> Option<ScreenRect> {
    let x = left.x.max(right.x);
    let y = left.y.max(right.y);
    let far_x = (i64::from(left.x) + i64::from(left.size.width))
        .min(i64::from(right.x) + i64::from(right.size.width));
    let far_y = (i64::from(left.y) + i64::from(left.size.height))
        .min(i64::from(right.y) + i64::from(right.size.height));
    let width = u32::try_from(far_x - i64::from(x)).ok()?;
    let height = u32::try_from(far_y - i64::from(y)).ok()?;
    (width > 0 && height > 0).then_some(ScreenRect {
        x,
        y,
        size: PixelSize { width, height },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_overlapping_work_areas_constrain_the_selected_monitor() {
        let monitor = ScreenRect {
            x: -900,
            y: 0,
            size: PixelSize {
                width: 900,
                height: 500,
            },
        };
        let areas = [0, 28, 1280, 772, (-900_i32) as u32, 32, 900, 440];
        assert_eq!(
            best_area(monitor, &areas),
            Some(ScreenRect {
                x: -900,
                y: 32,
                size: PixelSize {
                    width: 900,
                    height: 440
                },
            })
        );
        assert_eq!(best_area(monitor, &areas[..4]), None);
        assert_eq!(best_area(monitor, &areas[..7]), None);
    }
}
