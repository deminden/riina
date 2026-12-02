use super::super::{
    Attachment, attach,
    payload::{self, Kind},
    target::DropTarget,
};
use super::*;
use crate::platform::desktop_drop::Hover;
use std::ffi::OsString;
use windows::{
    Win32::{
        Foundation::POINTL,
        Graphics::Gdi::ClientToScreen,
        System::{Com::IDataObject, Ole::IDropTarget},
        UI::{
            Shell::SHCreateDataObject,
            WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE},
        },
    },
    core::w,
};

#[test]
fn returning_through_the_other_source_handle_reports_one_local_drop() -> windows::core::Result<()> {
    let player = || {
        Rc::new(Route {
            scale: Box::new(|| Some(2.0)),
            hover: Box::new(|_| {}),
            capture: Box::new(|_| None),
            active: Cell::new(None),
            generation: Cell::new(0),
        })
    };
    let owner = player();
    let peer = player();
    let register = |hwnd, route: &Rc<Route>| -> windows::core::Result<Key> {
        let key = Key { hwnd, token: 1 };
        let attachment = Attachment {
            token: key.token,
            route: Rc::downgrade(route),
            _apartment: Apartment::new()?,
        };
        ATTACHED.with_borrow_mut(|attached| attached.insert(hwnd, attachment));
        Ok(key)
    };
    let controls = register(1, &owner)?;
    let video = register(2, &owner)?;
    let other_player = register(3, &peer)?;
    let active = ActiveDrag::start(&owner).unwrap();
    let position = POINT { x: 120, y: 80 };
    assert!(ActiveDrag::start(&peer).is_none());
    assert!(!record_return(other_player, position));
    assert!(!record_return(
        Key {
            token: 0,
            ..controls
        },
        position
    ));
    assert!(record_return(video, position));
    assert!(active.returned_position(DRAGDROP_S_CANCEL).is_none());
    assert!(active.returned_position(DRAGDROP_S_DROP).is_none());
    assert!(record_return(video, position));
    assert_eq!(
        active.returned_position(DRAGDROP_S_DROP),
        Some(LogicalPosition::new(60.0, 40.0)),
    );
    assert!(active.returned_position(DRAGDROP_S_DROP).is_none());
    drop(active);
    assert!(!is_playlist_export());
    ATTACHED.with_borrow_mut(|attached| attached.clear());
    Ok(())
}

// Use the glue test's existing isolated Slint event loop for the two OLE routes.
pub(crate) fn exercise_playlist_drop_callbacks() -> Result<(), Box<dyn std::error::Error>> {
    let _ole = Apartment::new()?;
    let received = Rc::new(RefCell::new(Vec::new()));
    let previews = Rc::new(Cell::new(0));
    let route = |owner: bool| {
        let received = received.clone();
        let previews = previews.clone();
        Rc::new(Route {
            scale: Box::new(|| Some(2.0)),
            hover: Box::new(move |event| {
                if !owner
                    && matches!(
                        event,
                        Hover::Entered {
                            known_playable: true,
                            ..
                        }
                    )
                {
                    previews.set(previews.get() + 1);
                }
            }),
            capture: Box::new(move |position| {
                let received = received.clone();
                Some(Box::new(move |paths| {
                    received.borrow_mut().push((owner, position, paths));
                }))
            }),
            active: Cell::new(None),
            generation: Cell::new(0),
        })
    };
    let owner = route(true);
    let peer = route(false);
    let from = CallbackTarget::new(40, &owner)?;
    let to = CallbackTarget::new(480, &peer)?;
    let local = r"C:\Media\Clip #7.avi";
    let stream = "https://example.test/clip.mkv?sig=A%2fb";
    let payload = data::from_references(&[local.into(), stream.into()])?;

    // SAFETY: this empty Shell data object is populated only by the fixture.
    let uri_only: IDataObject = unsafe { SHCreateDataObject(None, None, None::<&IDataObject>) }?;
    payload::set_data(
        &uri_only,
        Kind::UriList,
        b"https://example.test/clip.mkv?sig=A%2fb\r\n\0",
    )?;
    to.enter(&uri_only)?;
    to.cancel()?;

    let active = ActiveDrag::start(&owner).ok_or("Could not start playlist drag fixture")?;
    to.enter(&payload)?;
    to.complete(&payload)?;
    assert!(active.returned_position(DRAGDROP_S_DROP).is_none());
    to.enter(&payload)?;
    to.cancel()?;
    assert!(active.returned_position(DRAGDROP_S_CANCEL).is_none());

    from.enter(&payload)?;
    from.complete(&payload)?;
    let position = LogicalPosition::new(60.0, 40.0);
    assert_eq!(active.returned_position(DRAGDROP_S_DROP), Some(position));
    assert!(active.returned_position(DRAGDROP_S_DROP).is_none());

    slint::invoke_from_event_loop(|| {
        let _ = slint::quit_event_loop();
    })?;
    slint::run_event_loop_until_quit()?;
    let order = vec![
        OsString::from(local.replace('\\', "/")),
        OsString::from(stream),
    ];
    assert_eq!(*received.borrow(), [(false, position, order)]);
    assert_eq!(previews.get(), 3);
    Ok(())
}

struct CallbackTarget {
    key: Key,
    target: IDropTarget,
    point: POINTL,
}

impl CallbackTarget {
    fn new(x: i32, route: &Rc<Route>) -> windows::core::Result<Self> {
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

    fn enter(&self, data: &IDataObject) -> windows::core::Result<()> {
        let mut effect = DROPEFFECT_COPY;
        // SAFETY: all arguments belong to this in-process callback fixture.
        unsafe {
            self.target
                .DragEnter(data, MODIFIERKEYS_FLAGS(0), self.point, &raw mut effect)
        }?;
        assert_eq!(effect, DROPEFFECT_COPY);
        Ok(())
    }

    fn complete(&self, data: &IDataObject) -> windows::core::Result<()> {
        let mut effect = DROPEFFECT_COPY;
        // SAFETY: the fixture entered with this live data object and owns the effect.
        unsafe {
            self.target
                .Drop(data, MODIFIERKEYS_FLAGS(0), self.point, &raw mut effect)
        }?;
        assert_eq!(effect, DROPEFFECT_COPY);
        Ok(())
    }

    fn cancel(&self) -> windows::core::Result<()> {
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
