use super::*;

#[test]
fn returning_drag_requires_move_and_a_peer_cannot_take_the_source_rows() {
    let both = NSDragOperation::Move | NSDragOperation::Copy;
    for (allowed, returning, expected, advertised) in [
        (
            both,
            Some(41),
            Some(DropIntent::Reorder(41)),
            NSDragOperation::Move,
        ),
        (NSDragOperation::Copy, Some(41), None, NSDragOperation::None),
        (NSDragOperation::None, Some(41), None, NSDragOperation::None),
        (both, None, Some(DropIntent::Copy), NSDragOperation::Copy),
        (NSDragOperation::Move, None, None, NSDragOperation::None),
        (
            NSDragOperation::Link,
            None,
            Some(DropIntent::Link),
            NSDragOperation::Link,
        ),
    ] {
        let intent = DropIntent::select(allowed, returning);
        assert_eq!(intent, expected);
        assert_eq!(
            intent.map_or(NSDragOperation::None, DropIntent::native),
            advertised
        );
    }
}

#[test]
fn a_changed_operation_retires_and_restores_the_same_offer_in_order() -> Result<(), &'static str> {
    let paths = vec![
        "/tmp/Clip #1.mkv".into(),
        "https://example.test/clip.mkv".into(),
    ];
    let mut preview = DragPreview::new(10, paths.clone()).ok_or("The test offer contains media")?;
    let point = Position {
        x: 45.0,
        y: 80.0,
        backing_scale: 2.0,
    };
    assert!(preview.update(None).is_none());
    assert!(
        matches!(preview.update(Some(point)), Some(Event::Entered(items, _)) if items == paths)
    );
    assert!(matches!(preview.update(Some(point)), Some(Event::Moved(_))));
    assert!(matches!(preview.update(None), Some(Event::Left)));
    assert!(preview.update(None).is_none());
    assert!(
        matches!(preview.update(Some(point)), Some(Event::Entered(items, _)) if items == paths)
    );
    Ok(())
}
