//! Translate OLE drag callbacks into ordered player events.
use super::{
    Event, Key, Preview,
    payload::{self, Kind},
    queue,
    source::{self, OfferOrigin},
};
use std::{cell::RefCell, path::PathBuf, ptr::NonNull};
use windows::{
    Win32::{
        Foundation::{E_POINTER, POINT, POINTL},
        Graphics::Gdi::ScreenToClient,
        System::{
            Com::IDataObject,
            Ole::{
                DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, IDropTarget,
                IDropTarget_Impl,
            },
            SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS},
        },
    },
    core::{Ref, Result, implement},
};

#[implement(IDropTarget)]
pub(super) struct DropTarget {
    key: Key,
    drag: RefCell<Option<Drag>>,
}

struct Drag {
    formats: Vec<payload::Format>,
    origin: OfferOrigin,
    link_only: bool,
    preview: Option<Preview>,
    position: Option<POINT>,
}

impl Drag {
    fn update(&mut self, position: Option<POINT>) -> Option<Event> {
        let previous = std::mem::replace(&mut self.position, position);
        match (previous, position) {
            (None, Some(point)) => Some(Event::Entered(self.preview.clone(), point)),
            (Some(last), Some(point)) if last != point => Some(Event::Motion(point)),
            (Some(_), None) => Some(Event::Finished),
            _ => None,
        }
    }
}

impl DropTarget {
    pub(super) fn interface(key: Key) -> IDropTarget {
        Self {
            key,
            drag: RefCell::new(None),
        }
        .into()
    }

    fn client(&self, point: &POINTL) -> Option<POINT> {
        let mut point = POINT {
            x: point.x,
            y: point.y,
        };
        // SAFETY: OLE is invoking this target for its attached HWND.
        unsafe { ScreenToClient(self.key.window(), &mut point) }
            .as_bool()
            .then_some(point)
    }
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let effect = Effect::new(effect)?;
        if self
            .drag
            .borrow_mut()
            .take()
            .is_some_and(|drag| drag.position.is_some())
        {
            queue(self.key, Event::Finished);
        }
        let Some(data) = data.as_ref() else {
            return Ok(());
        };
        let formats = payload::available(data);
        if formats.is_empty() {
            return Ok(());
        }
        // QueryGetData is advisory. Some Shell objects advertise a file format
        // they cannot render, including drag sources that supply only a URL.
        let files = formats
            .iter()
            .find(|format| format.kind == Kind::Files)
            .map_or_else(Vec::new, |format| format.read(data));
        let link_only = files.is_empty();
        let origin = source::classify_offer(self.key, data);
        let preview = if origin != OfferOrigin::External
            || (link_only
                && formats.iter().any(|format| {
                    matches!(format.kind, Kind::WideLink | Kind::AnsiLink | Kind::UriList)
                })) {
            Some(Preview::Playable)
        } else if !link_only {
            Some(Preview::Files(
                files.into_iter().map(PathBuf::from).collect(),
            ))
        } else {
            None
        };
        self.drag.replace(Some(Drag {
            formats,
            origin,
            link_only,
            preview,
            position: None,
        }));
        self.update_offer(keys, point, effect);
        Ok(())
    }

    fn DragOver(
        &self,
        keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.update_offer(keys, point, Effect::new(effect)?);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if self
            .drag
            .borrow_mut()
            .take()
            .is_some_and(|drag| drag.position.is_some())
        {
            queue(self.key, Event::Left);
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let effect = Effect::new(effect)?;
        let drag = self.drag.borrow_mut().take();
        if let (Some(drag), Some(data), Some(point)) = (drag, data.as_ref(), self.client(point)) {
            let origin = source::classify_offer(self.key, data);
            let accepted = effect.preferred(origin, drag.link_only, keys);
            if accepted != DROPEFFECT_NONE && source::record_return(self.key, data, point) {
                effect.set(accepted);
                return Ok(());
            }
            if accepted != DROPEFFECT_NONE
                && let Some(paths) = drag
                    .formats
                    .into_iter()
                    .map(|format| format.read(data))
                    .find(|paths| !paths.is_empty())
            {
                queue(self.key, Event::Drop(paths, point));
                effect.set(accepted);
                return Ok(());
            }
        }
        queue(self.key, Event::Finished);
        Ok(())
    }
}

impl DropTarget {
    fn update_offer(&self, keys: MODIFIERKEYS_FLAGS, point: &POINTL, effect: Effect) {
        let event = {
            let mut state = self.drag.borrow_mut();
            let Some(drag) = state.as_mut() else { return };
            let accepted = effect.preferred(drag.origin, drag.link_only, keys);
            let position = if accepted == DROPEFFECT_NONE {
                None
            } else {
                self.client(point)
            };
            if position.is_some() {
                effect.set(accepted);
            }
            drag.update(position)
        };
        if let Some(event) = event {
            queue(self.key, event);
        }
    }
}

struct Effect {
    output: NonNull<DROPEFFECT>,
    allowed: DROPEFFECT,
}

impl Effect {
    fn new(output: *mut DROPEFFECT) -> Result<Self> {
        let output = NonNull::new(output).ok_or(E_POINTER)?;
        // SAFETY: OLE lends a writable effect value for the callback.
        let allowed = unsafe { output.as_ptr().replace(DROPEFFECT_NONE) };
        Ok(Self { output, allowed })
    }

    fn preferred(
        &self,
        origin: OfferOrigin,
        link_only: bool,
        keys: MODIFIERKEYS_FLAGS,
    ) -> DROPEFFECT {
        let (shift, control) = (keys.0 & MK_SHIFT.0 != 0, keys.0 & MK_CONTROL.0 != 0);
        let can_copy = self.allowed.0 & DROPEFFECT_COPY.0 != 0;
        let can_link = link_only && self.allowed.0 & DROPEFFECT_LINK.0 != 0;
        // A source return reorders playlist rows. A native Move effect instead
        // asks the source application to remove the transferred data.
        if can_copy && origin == OfferOrigin::SourcePlaylist {
            return DROPEFFECT_COPY;
        }
        match (shift, control) {
            (true, true) if can_link => DROPEFFECT_LINK,
            (false, _) if can_copy => DROPEFFECT_COPY,
            (false, false) if can_link => DROPEFFECT_LINK,
            _ => DROPEFFECT_NONE,
        }
    }

    fn set(&self, effect: DROPEFFECT) {
        // SAFETY: this guard is used only while the callback's output is live.
        unsafe { self.output.as_ptr().write(effect) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_link_and_move_modifiers_only_offer_supported_operations() -> Result<()> {
        let mut allowed = DROPEFFECT_COPY | DROPEFFECT_LINK;
        let effect = Effect::new(&raw mut allowed)?;
        let link = MODIFIERKEYS_FLAGS(MK_SHIFT.0 | MK_CONTROL.0);
        assert_eq!(
            effect.preferred(OfferOrigin::External, true, link),
            DROPEFFECT_LINK
        );
        assert_eq!(
            effect.preferred(OfferOrigin::External, false, link),
            DROPEFFECT_NONE
        );
        assert_eq!(
            effect.preferred(OfferOrigin::PeerPlaylist, false, MK_SHIFT),
            DROPEFFECT_NONE
        );
        assert_eq!(
            effect.preferred(OfferOrigin::PeerPlaylist, false, MK_CONTROL),
            DROPEFFECT_COPY
        );
        assert_eq!(
            effect.preferred(OfferOrigin::SourcePlaylist, false, MK_SHIFT),
            DROPEFFECT_COPY
        );
        Ok(())
    }
}
