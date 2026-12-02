use super::workflows::switch;
use super::*;
use std::cell::Cell;

#[test]
fn series_prefix_activation_consumes_repeats_and_rows_describe_the_same_media() {
    let app = player(4);
    app.window().set_size(LogicalSize::new(1000.0, 460.0));
    app.global::<PlayerCatalogState>()
        .set_playlist(slint::ModelRc::new(slint::VecModel::from(vec![
            CatalogRow {
                token: "1".into(),
                label: "Show name - 1.avi".into(),
                series_prefix: "Show name - ".into(),
                episode_label: "1.avi".into(),
                ..Default::default()
            },
            CatalogRow {
                token: "2".into(),
                label: "Song title".into(),
                detail: "Recorded artist".into(),
                path: "song.ogg".into(),
                ..Default::default()
            },
        ])));
    let toggles = Rc::new(Cell::new(0));
    let observed = toggles.clone();
    app.global::<PlaylistInteraction>()
        .on_toggle_series_prefix(move |token| {
            assert_eq!(token, "1");
            observed.set(observed.get() + 1);
        });
    let plays = Rc::new(Cell::new(0));
    let observed = plays.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |_, _| observed.set(observed.get() + 1));
    switch(&app, 4);

    for music in [false, true] {
        if music {
            switch(&app, 0);
            let mode = app.global::<PlayerMusicModeState>();
            mode.set_music_mode(true);
            mode.set_music_mode_artwork_height(70.0);
            mode.set_music_mode_show_playlist(true);
            flush();
        }
        let row =
            ElementHandle::find_by_accessible_label(&app, "Song title, Recorded artist, song.ogg")
                .find(|item| item.accessible_role() == Some(AccessibleRole::ListItem));
        assert!(row.is_some());
        let prefix =
            ElementHandle::find_by_accessible_label(&app, "Show series prefix Show name - ")
                .find(|item| item.accessible_role() == Some(AccessibleRole::Button))
                .unwrap();
        prefix.invoke_accessible_default_action();
        let text: slint::SharedString = Key::Return.into();
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        app.window()
            .dispatch_event(WindowEvent::KeyPressRepeated { text: text.clone() });
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
        flush();
        assert_eq!(toggles.replace(0), 2);
    }
    assert_eq!(plays.get(), 0);
}
