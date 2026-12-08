use super::{DragPreview, Event, Key, Position, ROUTES, Route, lookup, queue, source};
use crate::platform::macos::pasteboard;
use objc2::{
    Message,
    ffi::object_setClass,
    msg_send,
    rc::Weak,
    runtime::{AnyClass, AnyObject, Bool, ClassBuilder, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::{NSDragOperation, NSDraggingInfo, NSEvent, NSPasteboardType, NSView};
use objc2_foundation::NSArray;
use std::rc::Rc;

type DragInfo = ProtocolObject<dyn NSDraggingInfo>;
const CONTENT_VIEW_CLASS: &std::ffi::CStr = c"RiinaAppKitContentView";

pub(super) struct Attachment {
    key: Key,
    view: Weak<NSView>,
    class: &'static AnyClass,
    original: &'static AnyClass,
    original_types: objc2::rc::Retained<NSArray<NSPasteboardType>>,
}

impl Attachment {
    pub(super) fn new(view: &NSView, route: &Rc<Route>) -> Option<Self> {
        let original = view.class();
        let class = destination_class(original)?;
        let original_types = view.registeredDraggedTypes();
        // SAFETY: only this main-thread view changes class. The subclass adds
        // no ivars and implements AppKit drag and mouse query methods.
        unsafe { AnyObject::set_class(view, class) };
        let key = Key::new(view);
        ROUTES.with_borrow_mut(|routes| routes.insert(key.view, (key, Rc::downgrade(route))));
        view.registerForDraggedTypes(&NSArray::from_slice(&pasteboard::types()));
        Some(Self {
            key,
            view: Weak::new(view),
            class,
            original,
            original_types,
        })
    }

    pub(super) fn owns(&self, view: &NSView) -> bool {
        self.view
            .load()
            .is_some_and(|attached| std::ptr::eq(&*attached, view))
    }
}

impl Drop for Attachment {
    fn drop(&mut self) {
        // Fails only while the thread is shutting down, when nothing is left to update.
        let _ = ROUTES.try_with(|routes| {
            let mut routes = routes.borrow_mut();
            if routes
                .get(&self.key.view)
                .is_some_and(|(key, _)| *key == self.key)
            {
                routes.remove(&self.key.view);
            }
        });
        if let Some(view) = self.view.load()
            && view.class() == self.class
        {
            view.unregisterDraggedTypes();
            // SAFETY: this restores the main-thread view's exact original class.
            // The subclass adds no storage and changes no lifetime methods.
            unsafe {
                object_setClass(
                    std::ptr::from_ref::<AnyObject>(&view).cast_mut(),
                    self.original,
                )
            };
            if !self.original_types.is_empty() {
                view.registerForDraggedTypes(&self.original_types);
            }
        }
    }
}

fn destination_class(original: &'static AnyClass) -> Option<&'static AnyClass> {
    let name = CONTENT_VIEW_CLASS;
    if let Some(class) = AnyClass::get(name) {
        return (class.superclass() == Some(original)).then_some(class);
    }
    let mut class = ClassBuilder::new(name, original)?;
    // SAFETY: the methods match the AppKit protocols for main-thread NSView instances.
    unsafe {
        class.add_method(sel!(draggingEntered:), entered as DragOperation<'_, '_>);
        class.add_method(sel!(draggingUpdated:), updated as DragOperation<'_, '_>);
        class.add_method(sel!(draggingExited:), exited as DragExit<'_, '_>);
        class.add_method(sel!(draggingEnded:), ended as DragEnd<'_, '_>);
        class.add_method(
            sel!(wantsPeriodicDraggingUpdates),
            wants_periodic_updates as DragUpdates<'_>,
        );
        class.add_method(
            sel!(prepareForDragOperation:),
            prepare as DropOperation<'_, '_>,
        );
        class.add_method(
            sel!(performDragOperation:),
            perform as DropOperation<'_, '_>,
        );
        class.add_method(
            sel!(acceptsFirstMouse:),
            accepts_first_mouse as FirstMouse<'_, '_>,
        );
        class.add_method(sel!(mouseDown:), mouse_down as MouseInput<'_, '_>);
        class.add_method(sel!(mouseUp:), mouse_up as MouseInput<'_, '_>);
    }
    Some(class.register())
}

type DragOperation<'view, 'drag> =
    extern "C-unwind" fn(&'view NSView, Sel, &'drag DragInfo) -> NSDragOperation;
type DragExit<'view, 'drag> = extern "C-unwind" fn(&'view NSView, Sel, Option<&'drag DragInfo>);
type DragEnd<'view, 'drag> = extern "C-unwind" fn(&'view NSView, Sel, &'drag DragInfo);
type DragUpdates<'view> = extern "C-unwind" fn(&'view NSView, Sel) -> Bool;
type DropOperation<'view, 'drag> =
    extern "C-unwind" fn(&'view NSView, Sel, &'drag DragInfo) -> Bool;
type FirstMouse<'view, 'event> =
    extern "C-unwind" fn(&'view NSView, Sel, Option<&'event NSEvent>) -> Bool;
type MouseInput<'view, 'event> = extern "C-unwind" fn(&'view NSView, Sel, &'event NSEvent);

extern "C-unwind" fn mouse_down(view: &NSView, _: Sel, event: &NSEvent) {
    if let Some((_, route)) = lookup(view) {
        route.mouse_down.replace(Some(event.retain()));
    }
    if let Some(original) = AnyClass::get(CONTENT_VIEW_CLASS).and_then(AnyClass::superclass) {
        // SAFETY: the installed view's superclass handles mouseDown: with this NSEvent.
        let (): () = unsafe { msg_send![super(view, original), mouseDown: event] };
    }
}

extern "C-unwind" fn mouse_up(view: &NSView, _: Sel, event: &NSEvent) {
    if let Some((_, route)) = lookup(view) {
        route.mouse_down.take();
    }
    if let Some(original) = AnyClass::get(CONTENT_VIEW_CLASS).and_then(AnyClass::superclass) {
        // SAFETY: the installed view's superclass handles mouseUp: with this NSEvent.
        let (): () = unsafe { msg_send![super(view, original), mouseUp: event] };
    }
}

extern "C-unwind" fn accepts_first_mouse(view: &NSView, _: Sel, event: Option<&NSEvent>) -> Bool {
    if let Some(event) = event
        && let Some((_, route)) = lookup(view)
        && let Some(accept) = route.first_click(view, event.locationInWindow())
    {
        return Bool::new(accept);
    }
    let Some(original) = AnyClass::get(CONTENT_VIEW_CLASS).and_then(AnyClass::superclass) else {
        return Bool::NO;
    };
    // SAFETY: the original class is this installed subclass's superclass and
    // implements NSView's acceptsFirstMouse: selector with a BOOL result.
    unsafe { msg_send![super(view, original), acceptsFirstMouse: event] }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DropIntent {
    Reorder(usize),
    Copy,
    Link,
}

impl DropIntent {
    fn select(allowed: NSDragOperation, returning: Option<usize>) -> Option<Self> {
        if let Some(id) = returning {
            // A return to the source playlist can only reorder its existing rows.
            return allowed
                .contains(NSDragOperation::Move)
                .then_some(Self::Reorder(id));
        }
        if allowed.contains(NSDragOperation::Copy) {
            Some(Self::Copy)
        } else {
            allowed
                .contains(NSDragOperation::Link)
                .then_some(Self::Link)
        }
    }

    fn native(self) -> NSDragOperation {
        match self {
            Self::Reorder(_) => NSDragOperation::Move,
            Self::Copy => NSDragOperation::Copy,
            Self::Link => NSDragOperation::Link,
        }
    }
}

fn intent(key: Key, info: &DragInfo) -> Option<DropIntent> {
    DropIntent::select(
        info.draggingSourceOperationMask(),
        source::returning(key, info),
    )
}

extern "C-unwind" fn entered(view: &NSView, _: Sel, info: &DragInfo) -> NSDragOperation {
    let Some((key, route)) = lookup(view) else {
        return NSDragOperation::None;
    };
    let paths = pasteboard::read_drop(&info.draggingPasteboard());
    if route
        .preview
        .replace(DragPreview::new(info.draggingSequenceNumber(), paths))
        .is_some_and(|preview| preview.shown)
    {
        queue(key, Event::Left);
    }
    proposal(view, key, &route, info)
}

extern "C-unwind" fn updated(view: &NSView, _: Sel, info: &DragInfo) -> NSDragOperation {
    lookup(view).map_or(NSDragOperation::None, |(key, route)| {
        proposal(view, key, &route, info)
    })
}

fn proposal(view: &NSView, key: Key, route: &Route, info: &DragInfo) -> NSDragOperation {
    let decision = intent(key, info);
    let position = decision.and_then(|_| Position::new(view, info.draggingLocation()));
    let event = {
        let mut preview = route.preview.borrow_mut();
        let Some(preview) = preview
            .as_mut()
            .filter(|preview| preview.sequence == info.draggingSequenceNumber())
        else {
            return NSDragOperation::None;
        };
        preview.update(position)
    };
    if let Some(event) = event {
        queue(key, event);
    }
    position
        .and(decision)
        .map_or(NSDragOperation::None, DropIntent::native)
}

extern "C-unwind" fn exited(view: &NSView, _: Sel, info: Option<&DragInfo>) {
    clear_preview(view, info.map(|info| info.draggingSequenceNumber()));
}

extern "C-unwind" fn ended(view: &NSView, _: Sel, info: &DragInfo) {
    clear_preview(view, Some(info.draggingSequenceNumber()));
}

fn clear_preview(view: &NSView, sequence: Option<isize>) {
    if let Some((key, route)) = lookup(view)
        && route
            .take_preview(sequence)
            .is_some_and(|preview| preview.shown)
    {
        queue(key, Event::Left);
    }
}

extern "C-unwind" fn wants_periodic_updates(_: &NSView, _: Sel) -> Bool {
    // Playlist hover already measures dwell time using the last reported position.
    Bool::NO
}

extern "C-unwind" fn prepare(view: &NSView, _: Sel, info: &DragInfo) -> Bool {
    let sequence = info.draggingSequenceNumber();
    let accepted = lookup(view).is_some_and(|(key, route)| {
        intent(key, info).is_some()
            && route
                .preview
                .borrow()
                .as_ref()
                .is_some_and(|preview| preview.sequence == sequence)
    });
    if !accepted {
        clear_preview(view, Some(sequence));
    }
    Bool::new(accepted)
}

extern "C-unwind" fn perform(view: &NSView, _: Sel, info: &DragInfo) -> Bool {
    let Some((key, route)) = lookup(view) else {
        return Bool::NO;
    };
    if route
        .take_preview(Some(info.draggingSequenceNumber()))
        .is_none()
    {
        return Bool::NO;
    }
    let decision = intent(key, info);
    let (Some(decision), Some(position)) = (decision, Position::new(view, info.draggingLocation()))
    else {
        queue(key, Event::Left);
        return Bool::NO;
    };
    if let DropIntent::Reorder(id) = decision {
        queue(key, Event::Returned(id, position));
        return Bool::YES;
    }
    let paths = pasteboard::read_drop(&info.draggingPasteboard());
    if !paths.is_empty() {
        queue(key, Event::Dropped(paths, position));
        Bool::YES
    } else {
        queue(key, Event::Left);
        Bool::NO
    }
}

#[cfg(test)]
mod tests;
