use crate::PreferencesWindow;
use slint::{
    ComponentHandle, SharedString,
    platform::{Key, WindowEvent, update_timers_and_animations},
};

fn press(window: &PreferencesWindow, text: impl Into<SharedString>) {
    let text = text.into();
    let events = [
        WindowEvent::KeyPressed { text: text.clone() },
        WindowEvent::KeyReleased { text },
    ];
    for event in events {
        window.window().dispatch_event(event);
    }
    update_timers_and_animations();
}

/// Neighbouring switches of the General page, from top to bottom.
fn switches(window: &PreferencesWindow) -> [bool; 5] {
    let settings = window.general_settings();
    [
        settings.get_play_when_entering_fullscreen(),
        settings.get_pause_when_leaving_fullscreen(),
        settings.get_pause_when_minimized(),
        settings.get_quit_when_no_opened_window(),
        settings.get_keep_open_on_file_end(),
    ]
}

#[test]
fn each_settings_switch_is_one_tab_stop_that_answers_plain_space() {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new().unwrap();
    window.show().unwrap();
    update_timers_and_animations();

    let mut answered = Vec::new();
    for stop in 0..40 {
        // Space may also close the group or leave the page.
        window.set_selected_pane(0);
        window
            .general_settings()
            .set_pause_resume_when_expanded(true);
        update_timers_and_animations();
        press(&window, Key::Tab);
        let before = switches(&window);
        window.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Alt.into(),
        });
        press(&window, " ");
        window.window().dispatch_event(WindowEvent::KeyReleased {
            text: Key::Alt.into(),
        });
        assert_eq!(switches(&window), before, "Alt+Space belongs to the system");
        press(&window, " ");
        if let Some(switch) =
            (0..before.len()).find(|&index| switches(&window)[index] != before[index])
        {
            answered.push((stop, switch));
        }
    }
    let step = |from: usize, to: usize| {
        let stop = |switch| {
            answered
                .iter()
                .find(|answer| answer.1 == switch)
                .unwrap_or_else(|| panic!("{answered:?}"))
                .0
        };
        stop(to) - stop(from)
    };
    assert_eq!([step(0, 1), step(1, 2), step(3, 4)], [1; 3], "{answered:?}");
}
