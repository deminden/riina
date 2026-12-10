//! Pin the messages that Settings shows when a section cannot be read.

use crate::PreferencesWindow;
use slint::ComponentHandle;

fn message<T>(result: Result<T, impl ToString>) -> String {
    match result {
        Ok(_) => String::new(),
        Err(error) => error.to_string(),
    }
}

#[test]
fn section_read_errors_keep_their_text() -> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;

    assert_eq!(
        message(super::audio_preferences::current_window(&window)),
        "Invalid audio device selection"
    );

    window.set_osd_timeout_text("soon".into());
    assert_eq!(
        message(super::osd_preferences::current_preferences(&window)),
        "Enter a numeric OSD auto-hide time"
    );
    window.set_osd_timeout_text("1".into());
    window.set_osd_text_size_text("4".into());
    assert_eq!(
        message(super::osd_preferences::current_preferences(&window)),
        "OSD text size must be between 5 and 500 points"
    );

    let network = window.network_settings();
    network.set_network_cache_pause_wait_text("later".into());
    assert_eq!(
        message(super::network_cache_preferences::current_window(&window)),
        "Buffer-before-start duration must be a number"
    );
    network.set_network_cache_pause_wait_text("1".into());
    network.set_network_cache_prefetch_secs_text("-1".into());
    assert_eq!(
        message(super::network_cache_preferences::current_window(&window)),
        "Prefetch duration must be a non-negative whole number"
    );

    let subtitles = window.subtitle_settings();
    subtitles.set_subtitle_position_text("low".into());
    assert_eq!(
        message(super::subtitle_position_preferences::current_window(
            &window
        )),
        "Enter a numeric subtitle position"
    );
    subtitles.set_subtitle_position_text("inf".into());
    assert_eq!(
        message(super::subtitle_position_preferences::current_window(
            &window
        )),
        "Enter a finite subtitle position"
    );
    subtitles.set_subtitle_align_x_index(9);
    assert_eq!(
        message(super::subtitle_position_preferences::current_window(
            &window
        )),
        "Invalid horizontal subtitle alignment"
    );

    window
        .global::<crate::InputControlSettings>()
        .set_control_pinch_index(99);
    assert_eq!(
        message(super::control_preferences::current_window(&window)),
        "Invalid pinch action"
    );

    window.set_pip_window_behavior_index(99);
    assert_eq!(
        message(super::pip_preferences::current_preferences(&window)),
        "Choose a valid PiP window behavior"
    );

    window.window_sizing().set_window_resize_option_index(99);
    assert_eq!(
        message(super::window_resize_preferences::from_preferences(&window)),
        "Choose a valid window resize option"
    );
    Ok(())
}
