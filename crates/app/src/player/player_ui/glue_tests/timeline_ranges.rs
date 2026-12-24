use super::Harness;
use i_slint_backend_testing::ElementHandle;
use riina_core::{Command, Phase, Playback};
use riina_ui::TimelineGesture;
use slint::{ComponentHandle, Model};
use std::path::Path;

pub(super) fn exercise_live_timeline(profile: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let harness = Harness::start(profile.join("live-timeline/preferences.json"), false)?;
    let app = &harness.app;
    app.show()?;
    let controls = app.controls_state();
    controls.set_controls_visible(true);
    controls.set_controls_rendered(true);
    let state = Playback {
        generation: 1,
        phase: Phase::Playing,
        position: Some(2.0),
        duration: None,
        seekable: false,
        ab_loop_a: Some(0.25),
        ..Playback::default()
    };
    harness.publish(state.clone())?;
    harness.expect(Command::SetColorOutput(riina_core::ColorOutput::default()));
    slint::platform::update_timers_and_animations();
    let slider = || {
        ElementHandle::find_by_accessible_label(app, "Playback position")
            .next()
            .unwrap()
    };
    let timeline = app.timeline_state();
    assert_eq!(timeline.get_position_label(), "00:02");
    assert_eq!(timeline.get_duration_label(), "--:--");
    assert_eq!(slider().accessible_enabled(), Some(false));
    assert_eq!(slider().accessible_value().as_deref(), Some("0"));
    assert!(
        ElementHandle::find_by_accessible_label(app, "A-B loop A")
            .next()
            .is_none()
    );
    slider().invoke_accessible_increment_action();
    let actions = app.control_actions();
    actions.invoke_timeline_gesture(TimelineGesture::Playhead);
    actions.invoke_seek_timeline(0.75);
    actions.invoke_set_ab_loop_point(0, 0.75);
    actions.invoke_timeline_gesture(TimelineGesture::Finished);
    harness.expect_idle();

    harness.publish(Playback {
        duration: Some(8.0),
        ..state.clone()
    })?;
    assert_eq!(slider().accessible_enabled(), Some(false));
    assert_eq!(slider().accessible_value_maximum(), Some(8.0));
    assert_eq!(slider().accessible_value().as_deref(), Some("2"));
    actions.invoke_seek_timeline(0.75);
    harness.expect_idle();

    harness.publish(Playback {
        duration: Some(8.0),
        seekable: true,
        ..state.clone()
    })?;
    assert_eq!(slider().accessible_enabled(), Some(true));
    slider().invoke_accessible_increment_action();
    harness.expect(Command::SeekTimeline {
        fraction: 0.375,
        exact: true,
    });

    actions.invoke_timeline_gesture(TimelineGesture::Playhead);
    harness.expect(Command::SetPaused(true));
    harness.publish(Playback {
        phase: Phase::Paused,
        paused: true,
        seekable: true,
        ..state
    })?;
    actions.invoke_seek_timeline(0.75);
    actions.invoke_set_ab_loop_point(0, 0.75);
    harness.expect_idle();
    actions.invoke_timeline_gesture(TimelineGesture::Finished);
    harness.expect(Command::SetPaused(false));
    app.hide()?;
    Ok(())
}

pub(super) fn exercise_timeline_generation(
    profile: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = profile.join("timeline-gesture");
    std::fs::create_dir(&path)?;
    let path = path.join("preferences.json");
    std::fs::write(&path, r#"{"timeline_follows_seek_type":true}"#)?;
    let harness = Harness::start(path, false)?;
    let snapshots = |generation, paused| Playback {
        generation,
        phase: if paused {
            Phase::Paused
        } else {
            Phase::Playing
        },
        paused,
        seekable: true,
        position: Some(2.0),
        duration: Some(8.0),
        ..Playback::default()
    };
    let hdr = Command::SetColorOutput(riina_core::ColorOutput::default());
    let actions = harness.app.control_actions();
    harness.publish(snapshots(1, false))?;
    harness.expect(hdr.clone());
    actions.invoke_timeline_gesture(TimelineGesture::Playhead);
    harness.expect(Command::SetPaused(true));
    actions.invoke_seek_timeline(0.5);
    harness.expect(Command::SeekTimeline {
        fraction: 0.5,
        exact: false,
    });
    let request = harness.app.get_media_request_generation();
    harness
        .app
        .set_media_request_generation(request.wrapping_add(1));
    actions.invoke_seek_timeline(0.6);
    harness.expect_idle();
    harness.publish(snapshots(2, false))?;
    harness.expect(hdr);
    actions.invoke_seek_timeline(0.75);
    actions.invoke_set_ab_loop_point(0, 1.0);
    harness.expect_idle();
    actions.invoke_timeline_gesture(TimelineGesture::Finished);
    harness.expect_idle();
    actions.invoke_seek_timeline(0.25);
    harness.expect(Command::SeekTimeline {
        fraction: 0.25,
        exact: false,
    });

    actions.invoke_timeline_gesture(TimelineGesture::LoopPoint);
    actions.invoke_set_ab_loop_point(0, 1.0);
    actions.invoke_timeline_gesture(TimelineGesture::Finished);
    harness.expect(Command::SetAbLoopPoint {
        point: riina_core::AbLoopPoint::A,
        value: Some(1.0),
    });
    harness.expect_idle();

    actions.invoke_timeline_gesture(TimelineGesture::Playhead);
    harness.expect(Command::SetPaused(true));
    actions.invoke_timeline_gesture(TimelineGesture::Finished);
    harness.expect(Command::SetPaused(false));
    Ok(())
}

pub(super) fn exercise_chapter_metadata_and_hover(
    harness: &Harness,
) -> Result<(), Box<dyn std::error::Error>> {
    use riina_core::Chapter;

    let app = &harness.app;
    let music = app.music_mode_state();
    let timeline = app.timeline_state();
    let catalog = app.catalog_state();
    let actions = app.control_actions();
    app.player_preferences()
        .set_thumbnail_preview_enabled(false);
    let mut playback = Playback {
        generation: 1,
        phase: Phase::Paused,
        paused: true,
        seekable: true,
        position: Some(1.25),
        duration: Some(10.0),
        title: "Recorded session".into(),
        artist: Some("File artist".into()),
        album: Some("Session album".into()),
        chapter_index: Some(0),
        chapter_performer: Some("Guest artist".into()),
        chapters: vec![
            Chapter {
                time: 1.0,
                title: Some("Opening".into()),
            },
            Chapter {
                time: 3.0,
                title: None,
            },
        ]
        .into(),
        ..Default::default()
    };
    harness.publish(playback.clone())?;
    assert_eq!(app.get_media_title(), "Recorded session");
    assert_eq!(music.get_music_title(), "Opening");
    assert_eq!(music.get_music_artist(), "Guest artist");
    assert_eq!(music.get_music_album(), "Session album");
    let menu_actions = app.menu_actions();
    let sidebar = app.sidebar_state();
    let menu = catalog.get_chapter_menu_rows();
    let first = menu.row_data(0).unwrap();
    assert_eq!(first.label, "00:01 – Opening");
    assert!(first.selected);
    let rows = catalog.get_chapters();
    music.set_music_mode(true);
    assert_eq!(app.get_window_title(), "Opening");
    assert!(
        catalog
            .get_chapters()
            .row_data(0)
            .is_some_and(|row| row.selected)
    );

    actions.invoke_timeline_hovered(0.5);
    assert!(timeline.get_timeline_preview_chapter().is_empty());
    actions.invoke_timeline_hovered(3.5);
    assert_eq!(timeline.get_timeline_preview_chapter(), "Chapter 1");
    assert_eq!(
        timeline.get_timeline_preview_label(),
        riina_core::time_label(Some(3.5))
    );
    actions.invoke_timeline_hovered(-1.0);
    assert!(timeline.get_timeline_preview_label().is_empty());
    harness.expect_idle();

    menu_actions.invoke_select_item(crate::CatalogSelection::Chapter, first.token.clone());
    harness.expect(Command::ActivateChapter {
        index: 0,
        start: 1.0,
        notify: false,
    });
    menu_actions.invoke_select_chapter_menu(first.token.clone());
    harness.expect(Command::ActivateChapter {
        index: 0,
        start: 1.0,
        notify: true,
    });

    playback.chapter_index = Some(1);
    playback.chapter_performer = None;
    sidebar.set_chapter_cursor(1);
    harness.publish(playback.clone())?;
    assert!(
        catalog
            .get_chapters()
            .row_data(1)
            .is_some_and(|row| row.selected)
    );
    assert!(rows.row_data(1).unwrap().selected);
    assert!(
        catalog
            .get_chapter_menu_rows()
            .row_data(0)
            .unwrap()
            .selected
    );
    assert_eq!(sidebar.get_chapter_cursor(), 1);
    assert_eq!(music.get_music_title(), "Recorded session");
    assert_eq!(music.get_music_artist(), "File artist");
    playback.position = Some(3.0);
    harness.publish(playback.clone())?;
    assert!(
        catalog
            .get_chapter_menu_rows()
            .row_data(1)
            .unwrap()
            .selected
    );

    playback.generation += 1;
    std::sync::Arc::make_mut(&mut playback.chapters)[1].time = 3661.0;
    harness.publish(playback.clone())?;
    harness.expect(Command::SetColorOutput(riina_core::ColorOutput::default()));
    assert_eq!(sidebar.get_chapter_cursor(), -1);
    assert_eq!(
        catalog.get_chapter_menu_rows().row_data(0).unwrap().label,
        "0:00:01 – Opening"
    );
    menu_actions.invoke_select_chapter_menu(first.token);
    harness.expect_idle();
    music.set_music_mode(false);
    failures_show_once(harness, playback)
}

fn failures_show_once(
    harness: &Harness,
    mut playback: Playback,
) -> Result<(), Box<dyn std::error::Error>> {
    let osd = harness.app.osd_state();
    playback
        .notices
        .push(riina_core::NoticeSeverity::Error, "mpv seek: failed".into());
    harness.publish(playback.clone())?;
    assert!(osd.get_video_osd_visible() && osd.get_video_osd_required());
    assert_eq!(osd.get_video_osd_text(), "This did not work");
    assert_eq!(osd.get_video_osd_detail(), "mpv seek: failed");

    osd.set_video_osd_visible(false);
    playback.position = Some(4.0);
    harness.publish(playback)?;
    assert!(!osd.get_video_osd_visible(), "a failure shows only once");
    Ok(())
}
