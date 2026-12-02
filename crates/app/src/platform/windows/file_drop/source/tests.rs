use super::super::Attachment;
use super::*;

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
