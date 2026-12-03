//! Route AppKit drag and activation queries through the receiving Slint view.
mod destination;
mod source;

use super::view::{content_view, top_left_point};
use crate::PlayerWindow;
use crate::platform::desktop_drop::{Hover, OpenDrop};
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSView};
use objc2_foundation::NSPoint;
use slint::{ComponentHandle, LogicalPosition, Window, winit_030::WinitWindowAccessor};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::OsString,
    rc::{Rc, Weak},
};

struct Route {
    scale: Box<dyn Fn() -> Option<f32>>,
    hover: Box<dyn Fn(Hover)>,
    capture: Box<dyn Fn(LogicalPosition) -> Option<OpenDrop>>,
    preview: RefCell<Option<DragPreview>>,
    first_click_player: RefCell<Option<slint::Weak<PlayerWindow>>>,
    mouse_down: RefCell<Option<Retained<NSEvent>>>,
}

pub(crate) use source::PlaylistDrag;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    view: usize,
    token: usize,
}

thread_local! {
    static ROUTES: RefCell<BTreeMap<usize, (Key, Weak<Route>)>> = const {
        RefCell::new(BTreeMap::new())
    };
    static NEXT_TOKEN: Cell<usize> = const { Cell::new(0) };
}

pub(crate) struct Registration {
    route: Rc<Route>,
    attachment: RefCell<Option<destination::Attachment>>,
}

pub(crate) fn register<T: ComponentHandle + 'static>(
    component: &T,
    hover: impl Fn(Hover) + 'static,
    capture: impl Fn(LogicalPosition) -> Option<OpenDrop> + 'static,
) -> Registration {
    let window = component.as_weak();
    let registration = Registration {
        route: Rc::new(Route {
            scale: Box::new(move || {
                let app = window.upgrade()?;
                app.window()
                    .is_visible()
                    .then(|| app.window().scale_factor())
            }),
            hover: Box::new(hover),
            capture: Box::new(capture),
            preview: RefCell::new(None),
            first_click_player: RefCell::new(None),
            mouse_down: RefCell::new(None),
        }),
        attachment: RefCell::new(None),
    };
    registration.attach(component.window());
    registration
}

impl Registration {
    pub(crate) fn set_first_click_player(&self, player: &PlayerWindow) {
        self.route
            .first_click_player
            .replace(Some(player.as_weak()));
    }

    pub(crate) fn attach(&self, window: &Window) {
        window.with_winit_window(|window| {
            let Some(view) = content_view(window) else {
                return;
            };
            if self
                .attachment
                .borrow()
                .as_ref()
                .is_some_and(|target| target.owns(view))
            {
                return;
            }
            drop(self.attachment.take());
            self.route.preview.take();
            self.route.mouse_down.take();
            self.attachment
                .replace(destination::Attachment::new(view, &self.route));
        });
    }
}

impl Key {
    fn new(view: &NSView) -> Self {
        Self {
            view: std::ptr::from_ref(view).addr(),
            token: NEXT_TOKEN.with(|next| next.replace(next.get().wrapping_add(1))),
        }
    }
}

fn lookup(view: &NSView) -> Option<(Key, Rc<Route>)> {
    ROUTES.with_borrow(|routes| {
        let (key, route) = routes.get(&std::ptr::from_ref(view).addr())?;
        Some((*key, route.upgrade()?))
    })
}

#[derive(Clone, Copy)]
struct Position {
    x: f64,
    y: f64,
    backing_scale: f64,
}

impl Position {
    fn new(view: &NSView, point: NSPoint) -> Option<Self> {
        let (x, y) = top_left_point(view, point);
        Some(Self {
            x,
            y,
            backing_scale: view.window()?.backingScaleFactor(),
        })
    }

    fn logical(self, slint_scale: f32) -> LogicalPosition {
        let factor = self.backing_scale / f64::from(slint_scale);
        LogicalPosition::new((self.x * factor) as f32, (self.y * factor) as f32)
    }
}

enum Event {
    Entered(Vec<OsString>, Position),
    Moved(Position),
    Left,
    Dropped(Vec<OsString>, Position),
    Returned(usize, Position),
}

struct DragPreview {
    sequence: isize,
    paths: Vec<OsString>,
    shown: bool,
}

impl DragPreview {
    fn new(sequence: isize, paths: Vec<OsString>) -> Option<Self> {
        (!paths.is_empty()).then_some(Self {
            sequence,
            paths,
            shown: false,
        })
    }

    fn update(&mut self, position: Option<Position>) -> Option<Event> {
        let was_shown = std::mem::replace(&mut self.shown, position.is_some());
        match (was_shown, position) {
            (false, Some(point)) => Some(Event::Entered(self.paths.clone(), point)),
            (true, Some(point)) => Some(Event::Moved(point)),
            (true, None) => Some(Event::Left),
            (false, None) => None,
        }
    }
}

fn queue(key: Key, event: Event) {
    // AppKit can run its drag loop while Slint is handling a window event.
    let _ = slint::invoke_from_event_loop(move || {
        let route = ROUTES.with_borrow(|routes| {
            let (attached, route) = routes.get(&key.view)?;
            (*attached == key).then_some(())?;
            route.upgrade()
        });
        if let Some(route) = route {
            route.deliver(event);
        }
    });
}

impl Route {
    fn take_preview(&self, sequence: Option<isize>) -> Option<DragPreview> {
        self.preview
            .borrow_mut()
            .take_if(|preview| sequence.is_none_or(|value| preview.sequence == value))
    }

    fn first_click(&self, view: &NSView, window_point: NSPoint) -> Option<bool> {
        let player = self.first_click_player.borrow().as_ref()?.upgrade()?;
        let point = Position::new(view, window_point)?.logical(player.window().scale_factor());
        player
            .invoke_is_video_first_click_target(point.x, point.y)
            .then(|| {
                player
                    .global::<riina_ui::PlayerPreferences>()
                    .get_control_accepts_first_mouse()
            })
    }

    fn deliver(&self, event: Event) {
        let Some(scale) = (self.scale)() else {
            (self.hover)(Hover::Left);
            return;
        };
        match event {
            Event::Entered(paths, position) => (self.hover)(Hover::files(
                paths.into_iter().map(Into::into).collect(),
                position.logical(scale),
            )),
            Event::Moved(position) => (self.hover)(Hover::Moved(position.logical(scale))),
            Event::Left => (self.hover)(Hover::Left),
            Event::Dropped(paths, position) => {
                let open = (self.capture)(position.logical(scale));
                (self.hover)(Hover::Left);
                if let Some(open) = open {
                    open(paths);
                }
            }
            Event::Returned(id, position) => {
                if let Some(reorder) = source::take_return(id) {
                    reorder(position.logical(scale));
                }
                (self.hover)(Hover::Left);
            }
        }
    }
}
