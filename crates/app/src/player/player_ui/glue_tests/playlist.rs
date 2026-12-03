use super::{Harness, drain_observations};
use riina_core::{Command, Phase, Playback};
use riina_ui::PlayerMenuActions;
use slint::{ComponentHandle, Model};
use std::path::Path;

pub(super) fn exercise_playlist_feedback(profile: &Path) -> Result<(), Box<dyn std::error::Error>> {
    use riina_core::{PlaylistChange, PlaylistFeedback};
    use riina_ui::PlayerOsdState;
    use std::num::NonZeroUsize;

    let harness = Harness::start(profile.join("playlist-feedback/preferences.json"), false)?;
    let app = &harness.app;
    let osd = app.global::<PlayerOsdState>();
    let mut state = Playback {
        generation: 1,
        phase: Phase::Paused,
        paused: true,
        ..Default::default()
    };
    harness.publish(state.clone())?;
    harness.expect(Command::SetHdrEnabledWithIcc {
        enabled: false,
        load_icc_profile: true,
    });
    let dialog = app.global::<riina_ui::PlayerDialogState>();
    assert!(dialog.invoke_append_playlist_url("https://example.com/episode.avi".into()));
    harness.expect(Command::AppendFiles(vec![
        "https://example.com/episode.avi".into(),
    ]));
    assert!(!osd.get_video_osd_text().contains("Added"));

    let first = PlaylistFeedback {
        sequence: 1,
        generation: 1,
        change: PlaylistChange::Added(NonZeroUsize::MIN),
    };
    state.playlist_feedback = Some(first);
    harness.publish(state.clone())?;
    assert_eq!(osd.get_video_osd_text(), "Added 1 Files to Playlist");

    app.global::<PlayerMenuActions>()
        .invoke_playlist_action(4, "".into());
    harness.expect(Command::ClearPlaylist);
    assert_eq!(osd.get_video_osd_text(), "Added 1 Files to Playlist");
    state.playlist_feedback = Some(PlaylistFeedback {
        sequence: 2,
        change: PlaylistChange::Cleared,
        ..first
    });
    harness.publish(state.clone())?;
    assert_eq!(osd.get_video_osd_text(), "Cleared Playlist");

    osd.set_video_osd_text("later feedback".into());
    harness.publish(state.clone())?;
    assert_eq!(osd.get_video_osd_text(), "later feedback");
    state.generation += 1;
    state.playlist_feedback = Some(PlaylistFeedback {
        sequence: 3,
        ..first
    });
    harness.publish(state)?;
    assert_ne!(osd.get_video_osd_text(), "Added 1 Files to Playlist");
    Ok(())
}

pub(super) fn exercise_playlist_footer_menus(
    profile: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    use i_slint_backend_testing::ElementHandle;
    use riina_ui::{
        PlaylistFooterMenu, PlaylistInteraction, PlaylistMenuOrigin, PlaylistPluginPopupState,
        PlaylistPopupInput,
    };
    use slint::platform::{Key, PointerEventButton, WindowEvent};
    let harness = Harness::start(profile.join("playlist-footer/preferences.json"), false)?;
    let app = &harness.app;
    let playlist = app.global::<PlaylistInteraction>();
    let sidebar = app.global::<riina_ui::PlayerSidebarState>();
    let popup = app.global::<PlaylistPluginPopupState>();
    let dialog = app.global::<riina_ui::PlayerDialogState>();
    let menu = app.global::<PlayerMenuActions>();
    let picked = std::rc::Rc::new(std::cell::Cell::new(None));
    let report = picked.clone();
    menu.on_browse_files(move |category| report.set(Some(category)));
    app.window().set_size(slint::PhysicalSize::new(600, 450));
    app.set_loaded(true);
    sidebar.set_sidebar(4);
    app.show()?;

    let flush = || -> Result<(), Box<dyn std::error::Error>> {
        drain_observations()?;
        slint::platform::update_timers_and_animations();
        Ok(())
    };
    let show = |origin, menu| -> Result<(), Box<dyn std::error::Error>> {
        playlist.invoke_request_playlist_footer_menu(origin, menu, 80.0, 300.0);
        flush()?;
        assert!(popup.get_shown(), "Could not open {menu:?} in {origin:?}");
        Ok(())
    };
    let choose = |title: &str| {
        let panel = popup.get_panels().row_data(0).unwrap();
        let index = panel
            .rows
            .iter()
            .position(|row| row.title == title)
            .unwrap();
        popup.invoke_input(
            PlaylistPopupInput::Choose,
            0,
            i32::try_from(index).unwrap(),
            0.0,
        );
        assert!(!popup.get_shown());
    };

    let sort = ElementHandle::find_by_accessible_label(app, "Sort playlist")
        .next()
        .expect("The playlist footer must be visible");
    sort.mock_single_click(PointerEventButton::Left);
    flush()?;
    assert!(popup.get_shown());
    let press = |key: Key| {
        let text: slint::SharedString = key.into();
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    };
    press(Key::Escape);
    flush()?;
    assert!(!popup.get_shown());
    press(Key::Return);
    flush()?;
    assert!(
        popup.get_shown(),
        "Escape must restore the Sort button's focus"
    );
    press(Key::End);
    app.window().dispatch_event(WindowEvent::KeyPressRepeated {
        text: Key::Return.into(),
    });
    assert!(popup.get_shown());
    harness.expect_idle();
    press(Key::Return);
    harness.expect(Command::SortPlaylist(
        riina_core::playlist::PlaylistSort::PathDescending,
    ));

    show(PlaylistMenuOrigin::Sidebar, PlaylistFooterMenu::Add)?;
    choose("Add File…");
    assert_eq!(picked.get(), Some(4));
    if !crate::platform::playlist_menu::MIXED_PLAYLIST_PICKER {
        show(PlaylistMenuOrigin::Sidebar, PlaylistFooterMenu::Add)?;
        choose("Add Folder…");
        assert_eq!(picked.get(), Some(5));
    }

    sidebar.set_sidebar(0);
    let music = app.global::<riina_ui::PlayerMusicModeState>();
    music.set_music_mode(true);
    music.set_music_mode_show_playlist(true);
    flush()?;
    show(PlaylistMenuOrigin::MusicMode, PlaylistFooterMenu::Sort)?;
    choose("File Path Descending");
    harness.expect(Command::SortPlaylist(
        riina_core::playlist::PlaylistSort::PathDescending,
    ));
    show(PlaylistMenuOrigin::MusicMode, PlaylistFooterMenu::Add)?;
    choose("Add URL…");
    assert!(dialog.get_url_dialog_visible());

    dialog.set_url_dialog_visible(false);
    flush()?;
    show(PlaylistMenuOrigin::MusicMode, PlaylistFooterMenu::Add)?;
    playlist.set_playlist_menu_generation(playlist.get_playlist_menu_generation().wrapping_add(1));
    choose("Add URL…");
    assert!(!dialog.get_url_dialog_visible());
    app.hide()?;
    Ok(())
}

pub(super) fn exercise_playlist_footer_selection(
    profile: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    use i_slint_backend_testing::ElementHandle;
    use riina_ui::{PlayerCatalogState, PlayerSidebarState, PlaylistInteraction};
    let harness = Harness::start(profile.join("playlist-selection/preferences.json"), false)?;
    let app = &harness.app;
    let playlist = app.global::<PlaylistInteraction>();
    app.global::<PlayerSidebarState>().set_sidebar(4);
    app.window().set_size(slint::PhysicalSize::new(760, 510));
    app.show()?;
    harness.publish(Playback {
        generation: 1,
        phase: Phase::Paused,
        paused: true,
        playlist: ["First", "Second"]
            .into_iter()
            .enumerate()
            .map(|(index, title)| riina_core::PlaylistEntry {
                id: i64::try_from(index).unwrap() + 1,
                filename: format!("{title}.mkv"),
                title: Some(title.into()),
                playing: index == 0,
                current: index == 0,
            })
            .collect::<Vec<_>>()
            .into(),
        ..Playback::default()
    })?;
    harness.expect(Command::SetHdrEnabledWithIcc {
        enabled: false,
        load_icc_profile: true,
    });
    slint::platform::update_timers_and_animations();
    let control = |label| {
        ElementHandle::find_by_accessible_label(app, label)
            .next()
            .unwrap()
    };
    let remove = control("Remove selected playlist entries");
    assert_eq!(remove.accessible_enabled(), Some(false));

    let first = control("First, First.mkv");
    first.invoke_accessible_default_action();
    assert_eq!(first.accessible_item_selected(), Some(true));
    assert_eq!(playlist.get_focused_playlist_token(), "1");
    harness.expect_idle();

    playlist.invoke_select_row(1, true, false);
    playlist.invoke_select_row(0, true, false);
    assert_eq!(first.accessible_item_selected(), Some(false));
    assert_eq!(remove.accessible_enabled(), Some(true));
    remove.invoke_accessible_default_action();
    harness.expect(Command::RemovePlaylistIds(vec![2]));
    assert_eq!(remove.accessible_enabled(), Some(false));
    remove.invoke_accessible_default_action();
    harness.expect_idle();

    let shuffle = control("Shuffle playlist");
    assert_eq!(shuffle.accessible_checkable(), Some(true));
    assert_eq!(shuffle.accessible_checked(), Some(false));
    app.global::<PlayerCatalogState>()
        .set_playlist_shuffled(true);
    assert_eq!(shuffle.accessible_checked(), Some(true));
    app.hide()?;
    Ok(())
}
