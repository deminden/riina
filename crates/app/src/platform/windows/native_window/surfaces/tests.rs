use super::*;
use crate::NativeVideoHost;

#[test]
fn absent_native_surfaces_never_report_successful_alignment() {
    i_slint_backend_testing::init_no_event_loop();
    let host = NativeVideoHost::new().unwrap();
    let app = PlayerWindow::new().unwrap();
    assert!(!align(host.window(), &app));
}

#[test]
fn unverified_alignment_discards_an_opaque_transition_cover() {
    i_slint_backend_testing::init_no_event_loop();
    let host = NativeVideoHost::new().unwrap();
    let app = PlayerWindow::new().unwrap();
    app.rendered_video().set_native_transition_frame(true);
    let _ = align(host.window(), &app);
    assert!(!app.rendered_video().get_native_transition_frame());
}

#[test]
fn alignment_slows_only_after_a_steady_second_and_speeds_up_on_any_mismatch() {
    let cadence = AlignmentCadence::default();
    for _ in 1..TICKS_UNTIL_SETTLED {
        assert_eq!(cadence.next(true), ALIGNMENT_RETRY);
    }
    assert_eq!(cadence.next(true), ALIGNMENT_SETTLED);
    assert_eq!(cadence.next(false), ALIGNMENT_RETRY);
    assert_eq!(cadence.next(true), ALIGNMENT_RETRY);
}
