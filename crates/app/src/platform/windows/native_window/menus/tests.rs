use super::*;

#[test]
fn opening_menu_refreshes_availability_without_waiting_for_coalescing_timer() {
    i_slint_backend_testing::init_no_event_loop();
    let host = NativeVideoHost::new().unwrap();
    let app = PlayerWindow::new().unwrap();
    install(&host, &app);
    app.set_loaded(true);
    app.set_reflection_known(true);
    app.set_video_mirrored(true);
    app.set_screenshot_available(true);
    app.global::<riina_ui::PlayerPreferences>()
        .set_subtitle_default_encoding("auto".into());
    app.global::<riina_ui::PlaybackSubtitleState>()
        .set_subtitle_encoding("SHIFT-JIS".into());
    app.invoke_native_menu_will_open();
    assert!(host.get_playback_loaded());
    assert!(host.get_reflection_menu_enabled());
    assert!(host.get_video_mirrored());
    assert!(host.get_screenshot_available());
    assert_eq!(host.get_subtitle_encoding(), "SHIFT-JIS");
    app.global::<riina_ui::PlayerCropState>()
        .set_crop_editing(true);
    app.invoke_native_menu_will_open();
    assert!(!host.get_playback_loaded());
    assert!(!host.get_reflection_menu_enabled());
    assert!(!host.get_screenshot_available());
}

#[test]
fn opening_menu_refreshes_rows_and_shortcuts_without_replaying_actions() {
    i_slint_backend_testing::init_no_event_loop();
    let host = NativeVideoHost::new().unwrap();
    let app = PlayerWindow::new().unwrap();
    install(&host, &app);
    app.global::<riina_ui::PlayerCatalogState>()
        .set_loop_label("AB loop".into());
    app.global::<riina_ui::PlayerCatalogState>()
        .set_playlist(ModelRc::new(slint::VecModel::from(vec![
            CatalogRow {
                token: "1".into(),
                label: "Playing media".into(),
                playing: true,
                ..CatalogRow::default()
            },
            CatalogRow {
                token: "2".into(),
                label: "Current queue entry".into(),
                current: true,
                ..CatalogRow::default()
            },
        ])));
    let tracks = ModelRc::new(slint::VecModel::from(vec![CatalogRow {
        token: "7".into(),
        label: "Commentary".into(),
        menu_label: "#7 [English] Commentary".into(),
        selected: true,
        ..CatalogRow::default()
    }]));
    app.global::<riina_ui::PlaybackAudioState>()
        .set_audio_tracks(tracks.clone());
    app.global::<riina_ui::PlaybackVideoState>()
        .set_video_tracks(tracks.clone());
    let subtitles = app.global::<riina_ui::PlaybackSubtitleState>();
    subtitles.set_subtitle_tracks(tracks.clone());
    subtitles.set_secondary_subtitle_tracks(tracks);
    app.global::<riina_ui::PlayerCatalogState>()
        .set_recent_open_menu_rows(slint::ModelRc::new(slint::VecModel::from(vec![
            crate::MenuCatalogRow {
                token: "new.mp4".into(),
                label: "New media".into(),
                selected: false,
            },
        ])));
    app.invoke_native_menu_will_open();
    assert_eq!(host.get_loop_label(), "AB loop");
    let playlist = host.get_playlist_menu_rows();
    assert!(!playlist.row_data(0).unwrap().selected);
    assert!(playlist.row_data(1).unwrap().selected);
    for menu in [
        host.get_audio_track_menu_rows(),
        host.get_video_track_menu_rows(),
        host.get_subtitle_track_menu_rows(),
        host.get_secondary_subtitle_menu_rows(),
    ] {
        let row = menu.row_data(0).unwrap();
        assert_eq!(row.label, "#7 [English] Commentary");
        assert_eq!(row.token, "7");
        assert!(row.selected);
    }
    assert_eq!(
        host.get_recent_open_menu_rows().row_data(0).unwrap().token,
        "new.mp4"
    );
    app.global::<riina_ui::PlayerCatalogState>()
        .set_recent_open_menu_rows(slint::ModelRc::new(slint::VecModel::from(Vec::<
            crate::MenuCatalogRow,
        >::new())));
    app.invoke_native_menu_will_open();
    assert_eq!(host.get_recent_open_menu_rows().row_count(), 0);
}
