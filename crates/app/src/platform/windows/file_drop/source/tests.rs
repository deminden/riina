use super::super::{
    Attachment, attach,
    payload::{self, Kind},
    target::DropTarget,
};
use super::*;
use crate::platform::desktop_drop::Hover;
use std::{
    ffi::OsString,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::POINTL,
        Graphics::Gdi::ClientToScreen,
        System::{
            Com::IDataObject,
            Ole::{DROPEFFECT_NONE, IDropTarget},
            SystemServices::{MK_CONTROL, MK_SHIFT},
        },
        UI::{
            Shell::SHCreateDataObject,
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, MWMO_INPUTAVAILABLE,
                MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, QS_ALLINPUT, WINDOW_EX_STYLE,
                WINDOW_STYLE, WM_QUIT,
            },
        },
    },
    core::w,
};

#[test]
fn the_playlist_handoff_tracks_the_physical_primary_mouse_button() {
    assert_eq!(physical_primary_button(false), VK_LBUTTON);
    assert_eq!(physical_primary_button(true), VK_RBUTTON);
}

fn released_position(
    active: &ActiveDrag,
    outcome: HRESULT,
    effect: DROPEFFECT,
) -> Option<LogicalPosition> {
    active.returned_position(active.take_release()?, outcome, effect)
}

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
    let paths = [r"C:\Media\Clip #7.avi".into()];
    let payload = data::from_references(&paths)?;
    let unrelated = data::from_references(&paths)?;
    let active = ActiveDrag::start(&owner, &payload)?.unwrap();
    let position = POINT { x: 120, y: 80 };
    assert!(ActiveDrag::start(&peer, &unrelated)?.is_none());
    assert_eq!(
        classify_offer(controls, &payload),
        OfferOrigin::SourcePlaylist
    );
    assert_eq!(
        classify_offer(other_player, &payload),
        OfferOrigin::PeerPlaylist
    );
    assert_eq!(classify_offer(video, &unrelated), OfferOrigin::External);
    assert!(!record_return(other_player, &payload, position));
    assert!(!record_return(video, &unrelated, position));
    assert!(!record_return(
        Key {
            token: 0,
            ..controls
        },
        &payload,
        position
    ));
    assert!(record_return(video, &payload, position));
    assert!(released_position(&active, DRAGDROP_S_CANCEL, DROPEFFECT_COPY).is_none());
    assert!(released_position(&active, DRAGDROP_S_DROP, DROPEFFECT_COPY).is_none());
    assert!(record_return(video, &payload, position));
    assert!(released_position(&active, DRAGDROP_S_DROP, DROPEFFECT::default()).is_none());
    assert!(record_return(video, &payload, position));
    assert_eq!(
        released_position(&active, DRAGDROP_S_DROP, DROPEFFECT_COPY),
        Some(LogicalPosition::new(60.0, 40.0)),
    );
    assert!(released_position(&active, DRAGDROP_S_DROP, DROPEFFECT_COPY).is_none());
    drop(active);
    assert_eq!(classify_offer(controls, &payload), OfferOrigin::External);
    ATTACHED.with_borrow_mut(|attached| attached.clear());
    Ok(())
}

#[test]
fn peer_hover_timer_runs_while_a_native_drag_dispatches() -> Result<(), Box<dyn std::error::Error>>
{
    const WORKER: &str = "RIINA_TEST_NATIVE_DRAG_LOOP";
    if std::env::var_os(WORKER).is_some() {
        return exercise_live_hover();
    }
    // The Winit backend registers a process-wide event proxy.
    let suite = module_path!()
        .split_once("::")
        .map_or(module_path!(), |(_, suite)| suite);
    let test = format!("{suite}::peer_hover_timer_runs_while_a_native_drag_dispatches");
    let mut child = std::process::Command::new(std::env::current_exe()?)
        .args(["--exact", &test])
        .env(WORKER, "1")
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait()? {
            return status
                .success()
                .then_some(())
                .ok_or_else(|| format!("Native drag test exited with {status}").into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.kill()?;
    child.wait()?;
    Err("Native drag loop timed out".into())
}

fn exercise_live_hover() -> Result<(), Box<dyn std::error::Error>> {
    use slint::{
        BackendSelector, Timer, winit_030::winit::platform::windows::EventLoopBuilderExtWindows,
    };

    let mut builder = slint::winit_030::winit::event_loop::EventLoop::with_user_event();
    builder.with_any_thread(true);
    BackendSelector::new()
        .backend_name("winit".into())
        .with_winit_event_loop_builder(builder)
        .select()?;

    let stationary = Rc::new(Cell::new(false));
    let hovered = stationary.clone();
    let route = |hover: Box<dyn Fn(Hover)>| {
        Rc::new(Route {
            scale: Box::new(|| Some(1.0)),
            hover,
            capture: Box::new(|_| None),
            active: Cell::new(None),
            generation: Cell::new(0),
        })
    };
    let owner = route(Box::new(|_| {}));
    let peer = route(Box::new(move |event| {
        if matches!(
            event,
            Hover::Entered {
                known_playable: true,
                ..
            }
        ) {
            let hovered = hovered.clone();
            Timer::single_shot(Duration::from_millis(150), move || hovered.set(true));
        }
    }));
    let from = CallbackTarget::new(40, &owner)?;
    let to = CallbackTarget::new(480, &peer)?;
    let payload = data::from_references(&["https://example.test/clip.mkv".into()])?;
    let outcome = Rc::new(RefCell::new(None));
    let posted = outcome.clone();
    Timer::single_shot(Duration::ZERO, move || {
        let finished = posted.clone();
        if let Err(error) = message_loop::post_start(from.key, move || {
            let _keep_source = from;
            let check = run_native_messages(&owner, &to, &payload, &stationary);
            finished.replace(Some(check));
            let _ = slint::quit_event_loop();
        }) {
            posted.replace(Some(Err(error.into())));
            let _ = slint::quit_event_loop();
        }
    });
    slint::run_event_loop_until_quit()?;
    outcome.take().ok_or("Native drag start did not run")?
}

fn run_native_messages(
    owner: &Rc<Route>,
    peer: &CallbackTarget,
    payload: &IDataObject,
    stationary: &Cell<bool>,
) -> Result<(), Box<dyn std::error::Error>> {
    let _active = ActiveDrag::start(owner, payload)?.ok_or("Could not start drag fixture")?;
    let _wake = message_loop::ModalWake::start()?;
    peer.enter(payload)?;
    let deadline = Instant::now() + Duration::from_secs(2);
    while !stationary.get() && Instant::now() < deadline {
        let mut message = MSG::default();
        // SAFETY: this reads the isolated UI thread's queue and dispatches a retrieved message.
        unsafe {
            if PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return Err("The test UI quit during the native drag loop".into());
                }
                DispatchMessageW(&raw const message);
            } else {
                MsgWaitForMultipleObjectsEx(None, 30, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
        }
    }
    peer.cancel()?;
    stationary
        .get()
        .then_some(())
        .ok_or_else(|| "Peer hover only advanced after the native drag loop ended".into())
}

// Use the glue test's existing isolated Slint event loop for the two OLE routes.
pub(crate) fn exercise_playlist_drop_callbacks() -> Result<(), Box<dyn std::error::Error>> {
    let _ole = Apartment::new()?;
    let received = Rc::new(RefCell::new(Vec::new()));
    let previews = Rc::new(Cell::new(0));
    let owner_leaves = Rc::new(Cell::new(0));
    let route = |owner: bool| {
        let received = received.clone();
        let previews = previews.clone();
        let owner_leaves = owner_leaves.clone();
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
                if owner && matches!(event, Hover::Left) {
                    owner_leaves.set(owner_leaves.get() + 1);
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
    let paths = [local.into(), stream.into()];
    let payload = data::from_references(&paths)?;
    let unrelated = data::from_references(&paths)?;

    // SAFETY: this empty Shell data object is populated only by the fixture.
    let uri_only: IDataObject = unsafe { SHCreateDataObject(None, None, None::<&IDataObject>) }?;
    payload::set_data(
        &uri_only,
        Kind::UriList,
        b"https://example.test/clip.mkv?sig=A%2fb\r\n\0",
    )?;
    to.enter(&uri_only)?;
    to.cancel()?;
    exercise_modifier_changes(&to, &uri_only)?;

    let active =
        ActiveDrag::start(&owner, &payload)?.ok_or("Could not start playlist drag fixture")?;
    to.enter(&payload)?;
    to.complete(&payload)?;
    assert!(released_position(&active, DRAGDROP_S_DROP, DROPEFFECT_COPY).is_none());
    to.enter(&payload)?;
    to.cancel()?;
    assert!(released_position(&active, DRAGDROP_S_CANCEL, DROPEFFECT_COPY).is_none());

    // The target can see an ordinary incoming drop while a local drag is active.
    // Matching contents do not turn that incoming drop into a reorder.
    from.enter(&unrelated)?;
    from.complete(&unrelated)?;
    assert!(released_position(&active, DRAGDROP_S_DROP, DROPEFFECT_COPY).is_none());
    from.enter(&payload)?;
    from.complete(&payload)?;
    let position = LogicalPosition::new(60.0, 40.0);
    let committed = Cell::new(None);
    active.finish_return(DRAGDROP_S_DROP, DROPEFFECT_COPY, |position| {
        committed.set(Some(position))
    });
    assert_eq!(committed.get(), Some(position));
    assert!(released_position(&active, DRAGDROP_S_DROP, DROPEFFECT_COPY).is_none());

    slint::invoke_from_event_loop(|| {
        let _ = slint::quit_event_loop();
    })?;
    slint::run_event_loop_until_quit()?;
    let order = vec![
        OsString::from(local.replace('\\', "/")),
        OsString::from(stream),
    ];
    assert_eq!(
        *received.borrow(),
        [(false, position, order.clone()), (true, position, order)]
    );
    assert_eq!(previews.get(), 5);
    assert_eq!(owner_leaves.get(), 2);
    Ok(())
}

fn exercise_modifier_changes(
    target: &CallbackTarget,
    data: &IDataObject,
) -> windows::core::Result<()> {
    target.enter_with(data, MK_SHIFT, DROPEFFECT_NONE)?;
    target.over(MK_CONTROL, DROPEFFECT_COPY)?;
    target.over(MK_SHIFT, DROPEFFECT_NONE)?;
    target.over(MK_CONTROL, DROPEFFECT_COPY)?;
    target.complete_with(data, MK_SHIFT, DROPEFFECT_NONE)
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
        self.enter_with(data, MODIFIERKEYS_FLAGS(0), DROPEFFECT_COPY)
    }

    fn enter_with(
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

    fn over(&self, keys: MODIFIERKEYS_FLAGS, expected: DROPEFFECT) -> windows::core::Result<()> {
        let mut effect = DROPEFFECT_COPY;
        // SAFETY: the fixture owns the live receiver and the effect value.
        unsafe { self.target.DragOver(keys, self.point, &raw mut effect) }?;
        assert_eq!(effect, expected);
        Ok(())
    }

    fn complete(&self, data: &IDataObject) -> windows::core::Result<()> {
        self.complete_with(data, MODIFIERKEYS_FLAGS(0), DROPEFFECT_COPY)
    }

    fn complete_with(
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
