//! Exercise OLE callbacks on an isolated native target without pointer input.
use crate::platform::windows::file_drop::{Key, Route, attach, target::DropTarget};
use std::rc::Rc;
use windows::{
    Win32::{
        Foundation::{POINT, POINTL},
        Graphics::Gdi::ClientToScreen,
        System::{
            Com::IDataObject,
            Ole::{DROPEFFECT, DROPEFFECT_COPY, IDropTarget},
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE},
    },
    core::w,
};

pub(super) struct CallbackTarget {
    pub(super) key: Key,
    target: IDropTarget,
    point: POINTL,
}

impl CallbackTarget {
    pub(super) fn new(x: i32, route: &Rc<Route>) -> windows::core::Result<Self> {
        // SAFETY: STATIC is a system class. The test owns this unshown window.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("Riina playlist drag callback test"),
                WINDOW_STYLE(0),
                x,
                80,
                320,
                220,
                None,
                None,
                None,
                None,
            )
        }?;
        let key = Key {
            hwnd: window.0 as isize,
            token: 1,
        };
        let mut target = Self {
            key,
            target: DropTarget::interface(key),
            point: POINTL::default(),
        };
        attach(key, route)?;
        let mut point = POINT { x: 120, y: 80 };
        // SAFETY: the unshown HWND and the writable point belong to this test.
        if !unsafe { ClientToScreen(window, &raw mut point) }.as_bool() {
            return Err(windows::core::Error::from_thread());
        }
        target.point = POINTL {
            x: point.x,
            y: point.y,
        };
        Ok(target)
    }

    pub(super) fn enter(&self, data: &IDataObject) -> windows::core::Result<()> {
        self.enter_with(data, MODIFIERKEYS_FLAGS(0), DROPEFFECT_COPY)
    }

    pub(super) fn enter_with(
        &self,
        data: &IDataObject,
        keys: MODIFIERKEYS_FLAGS,
        expected: DROPEFFECT,
    ) -> windows::core::Result<()> {
        let mut effect = DROPEFFECT_COPY;
        // SAFETY: all arguments belong to this in-process callback fixture.
        unsafe {
            self.target
                .DragEnter(data, keys, self.point, &raw mut effect)
        }?;
        assert_eq!(effect, expected);
        Ok(())
    }

    pub(super) fn over(
        &self,
        keys: MODIFIERKEYS_FLAGS,
        expected: DROPEFFECT,
    ) -> windows::core::Result<()> {
        let mut effect = DROPEFFECT_COPY;
        // SAFETY: the fixture owns the live receiver and the effect value.
        unsafe { self.target.DragOver(keys, self.point, &raw mut effect) }?;
        assert_eq!(effect, expected);
        Ok(())
    }

    pub(super) fn complete(&self, data: &IDataObject) -> windows::core::Result<()> {
        self.complete_with(data, MODIFIERKEYS_FLAGS(0), DROPEFFECT_COPY)
    }

    pub(super) fn complete_with(
        &self,
        data: &IDataObject,
        keys: MODIFIERKEYS_FLAGS,
        expected: DROPEFFECT,
    ) -> windows::core::Result<()> {
        let mut effect = DROPEFFECT_COPY;
        // SAFETY: the fixture entered with this live data object and owns the effect.
        unsafe { self.target.Drop(data, keys, self.point, &raw mut effect) }?;
        assert_eq!(effect, expected);
        Ok(())
    }

    pub(super) fn cancel(&self) -> windows::core::Result<()> {
        // SAFETY: the fixture owns the live in-process receiver.
        unsafe { self.target.DragLeave() }
    }
}

impl Drop for CallbackTarget {
    fn drop(&mut self) {
        // SAFETY: DestroyWindow retires only the hidden HWND created for this target.
        let _ = unsafe { DestroyWindow(self.key.window()) };
    }
}
