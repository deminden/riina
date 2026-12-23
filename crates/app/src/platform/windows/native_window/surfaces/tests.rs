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

#[test]
fn the_controls_popup_refuses_a_frame_whenever_its_styles_are_rewritten() {
    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
        },
        core::w,
    };
    // SAFETY: this hidden built-in window belongs to the test thread until it is destroyed below.
    unsafe {
        let popup = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Frameless controls test"),
            WS_POPUP,
            -32000,
            -32000,
            1,
            1,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        refuse_frame(popup).unwrap();
        // A recreated or realigned popup installs the same rule again.
        refuse_frame(popup).unwrap();
        for _ in 0..2 {
            SetWindowLongPtrW(popup, GWL_STYLE, (WS_POPUP | OVERLAY_FRAME).0 as isize);
            let style = GetWindowLongPtrW(popup, GWL_STYLE) as u32;
            assert_eq!(style & OVERLAY_FRAME.0, 0);
            assert_eq!(style & WS_POPUP.0, WS_POPUP.0);
        }
        DestroyWindow(popup).unwrap();
    }
}
