//! Hand a playlist gesture to an AppKit session rooted in the original mouse-down.
use super::{Key, lookup};
use crate::platform::macos::{pasteboard, view::content_view};
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::{NSObject, ProtocolObject},
};
use objc2_app_kit::{
    NSDragOperation, NSDraggingContext, NSDraggingInfo, NSDraggingItem, NSDraggingSession,
    NSDraggingSource, NSEvent, NSImage, NSImageNameMultipleDocuments, NSView,
};
use objc2_foundation::{NSArray, NSObjectProtocol, NSPoint, NSRect, NSSize};
use slint::{LogicalPosition, Window, winit_030::WinitWindowAccessor};
use std::cell::{Cell, RefCell};

type ReturnDrop = Box<dyn FnOnce(LogicalPosition)>;

struct Identity {
    origin: Key,
    id: usize,
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Identity]
    struct PlaylistSource;

    // SAFETY: NSObject supplies its protocol methods for the subclass.
    unsafe impl NSObjectProtocol for PlaylistSource {}

    // SAFETY: AppKit calls these NSDraggingSource methods on the main thread.
    unsafe impl NSDraggingSource for PlaylistSource {
        #[expect(non_snake_case, reason = "Name follows the AppKit dragging protocol")]
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn draggingSession_sourceOperationMaskForDraggingContext(
            &self,
            _: &NSDraggingSession,
            context: NSDraggingContext,
        ) -> NSDragOperation {
            if context == NSDraggingContext::WithinApplication {
                NSDragOperation::Copy | NSDragOperation::Move
            } else {
                NSDragOperation::Copy
            }
        }

        #[expect(non_snake_case, reason = "Name follows the AppKit dragging protocol")]
        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn draggingSession_endedAtPoint_operation(
            &self,
            _: &NSDraggingSession,
            _: NSPoint,
            _: NSDragOperation,
        ) {
            let id = self.ivars().id;
            // The destination queues its event before AppKit ends the session.
            let _ = slint::invoke_from_event_loop(move || retire(id));
        }
    }
);

struct Active {
    source: Retained<PlaylistSource>,
    return_drop: Option<ReturnDrop>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
    static NEXT: Cell<usize> = const { Cell::new(0) };
}

pub(crate) struct PlaylistDrag {
    view: Weak<NSView>,
    key: Key,
    down: Retained<NSEvent>,
}

impl PlaylistDrag {
    pub(crate) fn prepare(window: &Window) -> Option<Self> {
        if NSEvent::pressedMouseButtons() & 1 == 0 || ACTIVE.with_borrow(Option::is_some) {
            return None;
        }
        window.with_winit_window(|native| {
            let view = content_view(native)?;
            let (key, route) = lookup(view)?;
            let down = route.mouse_down.take()?;
            Some(Self {
                view: Weak::new(view),
                key,
                down,
            })
        })?
    }

    pub(crate) fn run(
        self,
        paths: &[String],
        return_drop: impl FnOnce(LogicalPosition) + 'static,
    ) -> Result<(), String> {
        let Some(view) = self
            .view
            .load()
            .filter(|view| lookup(view).is_some_and(|(key, _)| key == self.key))
        else {
            return Ok(());
        };
        if NSEvent::pressedMouseButtons() & 1 == 0 || ACTIVE.with_borrow(Option::is_some) {
            return Ok(());
        }
        let items = dragging_items(&view, &self.down, paths)?;
        if items.is_empty() {
            return Ok(());
        }
        let id = NEXT.with(|next| next.replace(next.get().wrapping_add(1)));
        let source = PlaylistSource::alloc(view.mtm()).set_ivars(Identity {
            origin: self.key,
            id,
        });
        // SAFETY: NSObject initializes the allocated subclass on the main thread.
        let source: Retained<PlaylistSource> = unsafe { msg_send![super(source), init] };
        ACTIVE.set(Some(Active {
            source: source.clone(),
            return_drop: Some(Box::new(return_drop)),
        }));
        // SAFETY: these are the AppKit method's arguments on the main thread.
        // Accept nil in case the button is released before AppKit starts.
        let started: Option<Retained<NSDraggingSession>> = unsafe {
            msg_send![&*view, beginDraggingSessionWithItems: &*items, event: &*self.down,
                source: ProtocolObject::<dyn NSDraggingSource>::from_ref(&*source)]
        };
        if started.is_none() {
            retire(id);
        }
        Ok(())
    }
}

fn dragging_items(
    view: &NSView,
    event: &NSEvent,
    paths: &[String],
) -> Result<Retained<NSArray<NSDraggingItem>>, String> {
    // SAFETY: AppKit exports a static image name for document drag previews.
    let image = NSImage::imageNamed(unsafe { NSImageNameMultipleDocuments });
    let point = view.convertPoint_fromView(event.locationInWindow(), None);
    let frame = NSRect::new(
        NSPoint::new(point.x - 16.0, point.y - 16.0),
        NSSize::new(32.0, 32.0),
    );
    let items = pasteboard::reference_urls(paths)?
        .into_iter()
        .map(|url| {
            let item = NSDraggingItem::initWithPasteboardWriter(
                NSDraggingItem::alloc(),
                ProtocolObject::from_ref(&*url),
            );
            // SAFETY: NSDraggingItem accepts an NSImage preview in view coordinates.
            unsafe {
                item.setDraggingFrame_contents(frame, image.as_deref().map(|image| &***image))
            };
            item
        })
        .collect::<Vec<_>>();
    Ok(NSArray::from_retained_slice(&items))
}

pub(super) fn returning(key: Key, info: &ProtocolObject<dyn NSDraggingInfo>) -> Option<usize> {
    let from = info.draggingSource()?;
    let identity = from.downcast_ref::<PlaylistSource>()?.ivars();
    (identity.origin == key).then_some(identity.id)
}

pub(super) fn take_return(id: usize) -> Option<ReturnDrop> {
    ACTIVE.with_borrow_mut(|active| {
        active
            .as_mut()
            .filter(|drag| drag.source.ivars().id == id)?
            .return_drop
            .take()
    })
}

fn retire(id: usize) {
    ACTIVE.with_borrow_mut(|active| active.take_if(|drag| drag.source.ivars().id == id));
}
