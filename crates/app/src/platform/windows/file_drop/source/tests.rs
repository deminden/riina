mod callback_target;

use super::super::{
    Attachment,
    payload::{self, Kind},
};
use super::*;
use crate::platform::desktop_drop::Hover;
use callback_target::CallbackTarget;
use riina_test_support::run_isolated_test;
use std::{
    ffi::OsString,
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::Win32::{
    System::{
        Com::IDataObject,
        Ole::DROPEFFECT_NONE,
        SystemServices::{MK_CONTROL, MK_SHIFT},
    },
    UI::{
        Shell::SHCreateDataObject,
        WindowsAndMessaging::{
            DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
            PeekMessageW, QS_ALLINPUT, WM_QUIT,
        },
    },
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
    run_isolated_test(
        module_path!(),
        "peer_hover_timer_runs_while_a_native_drag_dispatches",
        Duration::from_secs(8),
        |command| {
            command.env(WORKER, "1");
        },
    )?;
    Ok(())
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
    let file_previews = Rc::new(RefCell::new(Vec::new()));
    let owner_leaves = Rc::new(Cell::new(0));
    let route = |owner: bool| {
        let received = received.clone();
        let previews = previews.clone();
        let file_previews = file_previews.clone();
        let owner_leaves = owner_leaves.clone();
        Rc::new(Route {
            scale: Box::new(|| Some(2.0)),
            hover: Box::new(move |event| match event {
                Hover::Entered {
                    known_playable: true,
                    ..
                } if !owner => {
                    previews.set(previews.get() + 1);
                }
                Hover::Entered { paths, .. } if !owner => file_previews.borrow_mut().push(paths),
                Hover::Left if owner => owner_leaves.set(owner_leaves.get() + 1),
                _ => {}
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

    let uri_only = fixture_offer(
        Kind::UriList,
        b"https://example.test/clip.mkv?sig=A%2fb\r\n\0",
    )?;
    to.enter(&uri_only)?;
    to.cancel()?;
    exercise_modifier_changes(&to, &uri_only)?;

    let text_offer = |text| fixture_offer(Kind::Text, &payload::wide_bytes([text]));
    let text_link = text_offer(stream)?;
    let prose = text_offer("Notes about clip.mkv")?;
    to.enter(&text_link)?;
    to.complete(&text_link)?;
    to.enter_with(&prose, MK_CONTROL, DROPEFFECT_NONE)?;
    to.over(MK_CONTROL, DROPEFFECT_NONE)?;
    to.complete_with(&prose, MK_CONTROL, DROPEFFECT_NONE)?;
    to.enter(&text_link)?;
    to.complete_with(&prose, MK_CONTROL, DROPEFFECT_NONE)?;
    to.enter(&text_offer(local)?)?;
    to.cancel()?;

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
        [
            (false, position, vec![stream.into()]),
            (false, position, order.clone()),
            (true, position, order),
        ]
    );
    assert_eq!(previews.get(), 7);
    assert_eq!(*file_previews.borrow(), [vec![PathBuf::from(local)]]);
    assert_eq!(owner_leaves.get(), 2);
    Ok(())
}

fn fixture_offer(kind: Kind, bytes: &[u8]) -> windows::core::Result<IDataObject> {
    // SAFETY: the empty Shell data object receives only the fixture's transfer block.
    let data: IDataObject = unsafe { SHCreateDataObject(None, None, None::<&IDataObject>) }?;
    payload::set_data(&data, kind, bytes)?;
    Ok(data)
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
