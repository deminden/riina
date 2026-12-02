use super::*;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

fn install_preview(app: &PlayerWindow) {
    let state = app.global::<PlaybackTimelineState>();
    state.set_seekable(true);
    state.set_duration(100.0);
    state.set_thumbnail_preview_width(240.0);
    state.set_timeline_preview_label("0:25".into());
    state.set_timeline_preview_chapter("Chapter title".into());
    let pixels = SharedPixelBuffer::<Rgba8Pixel>::new(160, 90);
    state.set_timeline_thumbnail_image(Image::from_rgba8(pixels));
    app.global::<PlayerPreferences>()
        .set_thumbnail_preview_enabled(true);
    app.set_video_display_aspect_ratio(16.0 / 9.0);
    flush();
}

fn hover(app: &PlayerWindow, fraction: f32) -> ElementHandle {
    flush();
    let slider = field(app, "Playback position");
    let origin = slider.absolute_position();
    let size = slider.size();
    app.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(
            origin.x + size.width * fraction,
            origin.y + size.height / 2.0,
        ),
    });
    flush();
    slider
}

#[expect(
    clippy::expect_used,
    reason = "Preview must have visible geometry in the widget test"
)]
fn picture(app: &PlayerWindow) -> ElementHandle {
    ElementHandle::find_by_element_id(app, "TimelinePreview::picture")
        .next()
        .expect("Timeline picture should exist")
}

#[expect(
    clippy::expect_used,
    reason = "Caption must have visible geometry in the widget test"
)]
fn caption(app: &PlayerWindow) -> ElementHandle {
    ElementHandle::find_by_element_id(app, "TimelinePreview::caption")
        .next()
        .expect("Timeline caption should exist")
}

fn assert_side(element: &ElementHandle, slider: &ElementHandle, above: bool) {
    let reference_y = slider.absolute_position().y;
    let top = element.absolute_position().y;
    if above {
        assert!(top + element.size().height <= reference_y - 4.0);
    } else {
        assert!(top >= reference_y + slider.size().height + 4.0);
    }
}

fn assert_in_client(app: &PlayerWindow, element: &ElementHandle) {
    let origin = element.absolute_position();
    let size = element.size();
    assert!(origin.x >= 0.0 && origin.x + size.width <= app.get_window_width() + 0.1);
    assert!(origin.y >= 0.0 && origin.y + size.height <= app.get_window_height() + 0.1);
}

#[test]
fn floating_thumbnail_can_flip_independently_of_time_and_chapter() {
    let app = player(0);
    app.window().set_size(LogicalSize::new(800.0, 480.0));
    install_preview(&app);
    let layout = app.global::<PlayerLayoutState>();
    layout.set_control_bar_position_vertical(0.1);
    let slider = hover(&app, 0.5);
    assert_side(&caption(&app), &slider, true);
    let _ = field(&app, "0:25");
    assert_side(&picture(&app), &slider, true);

    layout.set_control_bar_position_vertical(0.65);
    let slider = hover(&app, 0.5);
    assert_side(&caption(&app), &slider, true);
    let thumbnail = picture(&app);
    assert_side(&thumbnail, &slider, false);
    assert_in_client(&app, &thumbnail);
    assert!((thumbnail.size().width - 240.0).abs() < 0.1);

    layout.set_osc_position(1);
    let slider = hover(&app, 0.02);
    let time = caption(&app);
    let thumbnail = picture(&app);
    assert_side(&time, &slider, false);
    assert!(thumbnail.absolute_position().y >= time.absolute_position().y + time.size().height);
    assert_in_client(&app, &thumbnail);
    assert_eq!(thumbnail.absolute_position().x, 0.0);

    app.global::<PlayerPreferences>()
        .set_thumbnail_preview_enabled(false);
    flush();
    assert_side(&caption(&app), &slider, false);
    assert!(
        ElementHandle::find_by_element_id(&app, "TimelinePreview::picture")
            .next()
            .is_none()
    );
    app.global::<PlayerControlsState>()
        .set_controls_visible(false);
    flush();
    assert!(
        ElementHandle::find_by_accessible_label(&app, "0:25")
            .next()
            .is_none()
    );
}

#[test]
fn feedback_covering_the_timeline_blocks_hover_only_at_the_pointer() {
    let app = player(0);
    app.window().set_size(LogicalSize::new(640.0, 180.0));
    app.global::<PlayerLayoutState>()
        .set_control_bar_position_vertical(0.5);
    install_preview(&app);
    let osd = app.global::<PlayerOsdState>();
    osd.set_video_osd_text("Added 2 Files to Playlist".into());

    hover(&app, 0.12);
    let _ = caption(&app);
    osd.set_video_osd_visible(true);
    flush();
    assert!(
        ElementHandle::find_by_element_id(&app, "TimelinePreview::caption")
            .next()
            .is_none()
    );

    hover(&app, 0.88);
    let _ = caption(&app);
    hover(&app, 0.12);
    osd.set_video_osd_visible(false);
    flush();
    let _ = caption(&app);
}

#[test]
fn feedback_cards_leave_the_accessibility_tree_when_the_fade_finishes() {
    let app = player(0);
    let state = app.global::<PlayerOsdState>();
    state.set_video_osd_text("Playback message".into());
    state.set_screenshot_preview_path("capture.png".into());
    let cards = [
        "PlaybackOsd::root",
        "SeekOsd::root",
        "ScreenshotPreview::root",
    ];
    let visible = || cards.map(|id| ElementHandle::find_by_element_id(&app, id).next().is_some());
    assert_eq!(visible(), [false; 3]);

    state.set_video_osd_visible(true);
    state.set_seek_osd_visible(true);
    state.set_screenshot_preview_visible(true);
    flush();
    assert_eq!(visible(), [true; 3]);

    app.global::<PlayerPreferences>()
        .set_disable_animations(false);
    state.set_video_osd_visible(false);
    state.set_seek_osd_visible(false);
    state.set_screenshot_preview_visible(false);
    flush();
    assert_eq!(visible(), [true; 3]);
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(550));
    flush();
    assert_eq!(visible(), [false; 3]);

    app.set_loaded(false);
    app.global::<PlayerPreferences>()
        .set_disable_animations(true);
    state.set_video_osd_visible(true);
    flush();
    assert_eq!(visible(), [false; 3]);
    state.set_video_osd_external(true);
    flush();
    assert_eq!(visible(), [true, false, false]);
}

#[test]
fn a_fading_sidebar_still_blocks_the_timeline_preview_under_it() {
    let app = player(0);
    app.window().set_size(LogicalSize::new(880.0, 500.0));
    install_preview(&app);
    app.global::<PlayerLayoutState>()
        .set_control_bar_position_vertical(0.35);
    let appearance = app.global::<PlayerAppearance>();
    appearance.set_platform_macos(true);
    appearance.set_system_reduce_motion(true);
    app.global::<PlayerPreferences>()
        .set_disable_animations(false);
    let sidebars = app.global::<PlayerSidebarState>();
    sidebars.set_sidebar(6);
    flush();
    let advance = |ms| {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(ms));
        flush();
    };
    advance(600);
    hover(&app, 0.5);
    let _ = caption(&app);

    sidebars.set_sidebar(0);
    flush();
    advance(220);
    let slider = hover(&app, 0.9);
    let origin = slider.absolute_position();
    let size = slider.size();
    assert!(origin.x + size.width * 0.9 > 520.0);
    assert!(
        ElementHandle::find_by_element_id(&app, "PlayerSidebarFrame::root")
            .next()
            .is_some()
    );
    assert!(
        ElementHandle::find_by_element_id(&app, "TimelinePreview::caption")
            .next()
            .is_none()
    );

    advance(100);
    hover(&app, 0.9);
    let _ = caption(&app);
}

#[test]
fn music_mode_preview_uses_the_whole_client_and_scales_in_a_short_strip() {
    let app = player(0);
    let music = app.global::<PlayerMusicModeState>();
    music.set_music_mode(true);
    music.set_music_mode_show_playlist(false);
    app.window().set_size(LogicalSize::new(300.0, 390.0));
    install_preview(&app);
    let slider = hover(&app, 0.5);
    let thumbnail = picture(&app);
    assert_side(&thumbnail, &slider, true);
    assert!(thumbnail.absolute_position().y < 300.0);
    assert!((thumbnail.size().width - 240.0).abs() < 0.1);
    assert_in_client(&app, &thumbnail);

    music.set_music_mode_show_album_art(false);
    app.window().set_size(LogicalSize::new(300.0, 72.0));
    let slider = hover(&app, 0.5);
    let thumbnail = picture(&app);
    let time = field(&app, "0:25");
    let chapter = ElementHandle::find_by_element_id(&app, "TimelinePreview::chapter-label")
        .next()
        .expect("Timeline chapter should exist");
    assert!(chapter.absolute_position().x >= time.absolute_position().x + time.size().width);
    assert!((chapter.absolute_position().y - time.absolute_position().y).abs() < 0.1);
    let caption = caption(&app);
    assert_side(&caption, &slider, true);
    assert_side(&thumbnail, &slider, true);
    assert!(
        thumbnail.absolute_position().y + thumbnail.size().height <= caption.absolute_position().y
    );
    assert!(thumbnail.size().width < 240.0 && thumbnail.size().height >= 12.0);
    assert_in_client(&app, &thumbnail);
}
