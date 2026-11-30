use super::*;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use riina_ui::{CatalogSelection, PlayerMenuActions, PlayerMusicModeState, PlayerPreferences};
use slint::{
    PhysicalSize,
    platform::{Key, WindowEvent, update_timers_and_animations},
};
use std::{cell::RefCell, rc::Rc};

#[test]
fn chapter_rows_recycle_and_keep_their_keyboard_anchor() -> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    for music_mode in [false, true] {
        exercise_chapter_rows(music_mode)?;
    }
    Ok(())
}

fn exercise_chapter_rows(music_mode: bool) -> Result<(), slint::PlatformError> {
    const LAST: i32 = 2047;
    let app = PlayerWindow::new()?;
    app.set_loaded(true);
    app.global::<PlayerPreferences>()
        .set_disable_animations(true);
    let sidebar = app.global::<PlayerSidebarState>();
    sidebar.set_playlist_at_leading(false);
    sidebar.set_sidebar(3);
    sidebar.set_remembered_playlist_pane(3);
    let music = app.global::<PlayerMusicModeState>();
    music.set_music_mode(music_mode);
    music.set_music_mode_show_playlist(music_mode);
    music.set_music_mode_show_album_art(false);
    app.window().set_size(PhysicalSize::new(760, 510));
    app.show()?;
    let chapters = Playback {
        generation: 1,
        chapters: (0..=LAST)
            .map(|index| Chapter {
                time: f64::from(index + 1),
                title: Some(format!("Test chapter {index}")),
            })
            .collect::<Vec<_>>()
            .into(),
        ..Playback::default()
    };
    let actions = Rc::new(RefCell::new(Vec::new()));
    let recorded = actions.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |kind, token| recorded.borrow_mut().push((kind, token)));
    let flush = || {
        update_timers_and_animations();
        i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
        update_timers_and_animations();
    };
    let release = |text: SharedString| {
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
        flush();
    };
    let press = |text: SharedString| {
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        release(text);
    };
    let row = |name| {
        ElementHandle::find_by_accessible_label(&app, name)
            .find(|element| element.accessible_role() == Some(AccessibleRole::ListItem))
    };
    update(&app, None, &chapters);
    flush();
    assert!(row("Test chapter 2047").is_none(), "recycle offscreen rows");
    row("Test chapter 0")
        .unwrap()
        .invoke_accessible_default_action();
    flush();
    assert!(sidebar.get_chapter_rows_focused());
    assert_eq!(sidebar.get_chapter_cursor(), 0);
    assert_eq!(
        row("Test chapter 0").unwrap().accessible_item_selected(),
        Some(true)
    );
    assert!(actions.borrow().is_empty());
    row("Test chapter 0")
        .unwrap()
        .invoke_accessible_default_action();
    flush();
    assert_eq!(
        row("Test chapter 0").unwrap().accessible_item_selected(),
        Some(false)
    );
    assert!(actions.borrow().is_empty());
    ElementHandle::find_by_accessible_label(&app, "Play Test chapter 0")
        .find(|element| element.accessible_role() == Some(AccessibleRole::Button))
        .unwrap()
        .invoke_accessible_default_action();
    flush();
    assert_eq!(sidebar.get_chapter_cursor(), -1);
    assert_eq!(actions.take().len(), 1);
    press(Key::End.into());
    assert_eq!(sidebar.get_chapter_cursor(), LAST);
    let scroll_y = sidebar.get_chapters_scroll_y();
    assert!(
        scroll_y < -80_000.0,
        "scroll offset {scroll_y} in Music Mode={music_mode}"
    );
    assert!(row("Test chapter 0").is_none());
    assert!(row("Test chapter 2047").is_some());

    let enter = SharedString::from(Key::Return);
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: enter.clone(),
    });
    app.window().dispatch_event(WindowEvent::KeyPressRepeated {
        text: enter.clone(),
    });
    release(enter);
    let last_token = app
        .global::<PlayerCatalogState>()
        .get_chapters()
        .row_data(LAST as usize)
        .unwrap()
        .token;
    assert_eq!(actions.take(), [(CatalogSelection::Chapter, last_token)]);
    assert_eq!(sidebar.get_chapter_cursor(), -1);
    assert_eq!(sidebar.get_chapter_focus(), LAST);

    press(Key::UpArrow.into());
    assert_eq!(sidebar.get_chapter_cursor(), LAST - 1);
    let mut items = chapters.chapters.to_vec();
    items.insert(
        0,
        Chapter {
            time: 0.0,
            title: None,
        },
    );
    let mut refreshed = chapters.clone();
    refreshed.chapters = items.clone().into();
    update(&app, Some(&chapters), &refreshed);
    flush();
    assert_eq!(sidebar.get_chapter_focus(), LAST);
    assert_eq!(sidebar.get_chapter_cursor(), LAST);

    items.remove(LAST as usize);
    let mut removed = refreshed.clone();
    removed.chapters = items.into();
    update(&app, Some(&refreshed), &removed);
    flush();
    assert_eq!(sidebar.get_chapter_cursor(), -1);
    press(Key::Home.into());
    assert_eq!(sidebar.get_chapter_focus(), 0);
    assert!(row("Test chapter 0").is_some());
    Ok(())
}
