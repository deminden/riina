use crate::PreferencesWindow;
use i_slint_backend_testing::ElementHandle;
use slint::{
    ComponentHandle, SharedString,
    platform::{Key, PointerEventButton, WindowEvent, update_timers_and_animations},
};
use std::{cell::Cell, rc::Rc};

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

#[test]
fn an_edited_field_is_stored_when_editing_ends_and_escape_restores_it() {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new().unwrap();
    let saves = Rc::new(Cell::new(0));
    let counted = saves.clone();
    window.on_settings_changed(move || counted.set(counted.get() + 1));
    window.show().unwrap();
    let text = || window.audio_settings().get_audio_threads_text();
    let click = |label: &str| {
        ElementHandle::find_by_accessible_label(&window, label)
            .next()
            .unwrap()
            .mock_single_click(PointerEventButton::Left);
        update_timers_and_animations();
    };
    let edit = |digit: &str| {
        window.set_selected_pane(3);
        update_timers_and_animations();
        window.audio_settings().set_audio_threads_text("".into());
        click("Audio decoding threads");
        press(&window, digit);
        assert_eq!(text(), digit);
    };

    edit("2");
    press(&window, Key::Return);
    assert_eq!(saves.take(), 1);
    press(&window, Key::Tab);
    assert_eq!(saves.take(), 0, "Return already stored the edit");

    edit("3");
    press(&window, Key::Tab);
    assert_eq!((saves.take(), text().as_str()), (1, "3"));

    edit("4");
    window.set_selected_pane(4);
    update_timers_and_animations();
    assert_eq!((saves.take(), text().as_str()), (1, "4"));

    edit("5");
    window.invoke_finish_field_edit();
    assert_eq!((saves.take(), text().as_str()), (1, "5"));

    edit("6");
    press(&window, Key::Escape);
    press(&window, Key::Tab);
    assert_eq!((saves.take(), text().as_str()), (0, ""));
}
