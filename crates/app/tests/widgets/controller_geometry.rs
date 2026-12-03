//! Player controller geometry and its initial pointer interaction.
use super::*;

#[test]
fn floating_controller_and_timeline_follow_resize_without_advancing_animations() {
    let app = player(0);
    app.global::<PlayerPreferences>()
        .set_disable_animations(false);
    let controller = ElementHandle::find_by_element_id(&app, "PlayerController::root")
        .next()
        .unwrap();
    let timeline = field(&app, "Playback position");

    for (width, height) in [(320.0, 180.0), (720.0, 440.0), (320.0, 180.0)] {
        app.window().set_size(LogicalSize::new(width, height));
        flush();
        let body_width = controller.size().width;
        assert!((body_width - (width - 2.0_f32).min(460.0)).abs() < 0.1);
        for item in [&controller, &timeline] {
            let center = item.absolute_position().x + item.size().width / 2.0;
            assert!((center - width / 2.0).abs() < 0.1);
        }
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "The checked-in triangle must provide the geometry under test"
)]
fn play_triangle_center() -> f32 {
    let svg =
        roxmltree::Document::parse(include_str!("../../../../assets/icons/osc-play.svg")).unwrap();
    let root = svg.root_element();
    let view_box = root.attribute("viewBox").unwrap();
    let view: Vec<f32> = view_box
        .split_ascii_whitespace()
        .map(|value| value.parse().unwrap())
        .collect();
    let [origin, _, width, _]: [f32; 4] = view.try_into().unwrap();
    assert!(width.is_finite() && width > 0.0);

    // The asset uses an absolute move, a relative vertical edge, an absolute
    // line to the tip and a close. A triangle's centroid averages its vertices.
    let path = root
        .children()
        .find(|node| node.tag_name().name() == "path")
        .unwrap()
        .attribute("d")
        .unwrap();
    let (base, rest) = path.strip_prefix('M').unwrap().split_once('v').unwrap();
    let (height, tip) = rest.split_once('L').unwrap();
    let x_coordinate = |point: &str| {
        let (x, y) = point.split_once(' ').unwrap();
        assert!(y.parse::<f32>().unwrap().is_finite());
        x.parse::<f32>().unwrap()
    };
    let base_x = x_coordinate(base);
    let tip_x = x_coordinate(tip.strip_suffix('z').unwrap());
    assert!(
        height
            .parse::<f32>()
            .is_ok_and(|height| height.is_finite() && height != 0.0)
    );
    assert!(base_x.is_finite() && tip_x.is_finite() && base_x != tip_x);
    ((base_x + base_x + tip_x) / 3.0 - origin) / width
}

#[test]
fn transport_center_is_independent_of_audio_and_toolbar_population() {
    let triangle_center = play_triangle_center();
    let app = player(0);
    app.set_paused(true);
    app.global::<riina_ui::PlayerControlsState>()
        .set_controls_visible(true);
    app.global::<riina_ui::PlayerLayoutState>()
        .set_osc_position(0);
    for order in [vec![], vec![0], vec![7, 2, 1, 0], vec![7, 2, 1, 0, 6]] {
        app.global::<riina_ui::PlayerControlsState>()
            .set_toolbar_visible_order(slint::ModelRc::new(slint::VecModel::from(order)));
        for has_audio in [false, true] {
            app.global::<riina_ui::PlaybackAudioState>()
                .set_has_active_audio_track(has_audio);
            for compact in [false, true] {
                app.global::<riina_ui::PlayerAppearance>()
                    .set_compact_ui(compact);
                for (leading, trailing) in [(0, 0), (5, 0), (0, 5)] {
                    app.global::<riina_ui::PlayerSidebarState>()
                        .set_leading_sidebar(leading);
                    app.global::<riina_ui::PlayerSidebarState>()
                        .set_sidebar(trailing);
                    flush();
                    let play = button(&app, "Play");
                    let play_glyph = descendant(&play, "Tool::glyph");
                    let center = play.absolute_position().x + play.size().width / 2.0;
                    let expected = if leading != 0 {
                        680.0
                    } else if trailing != 0 {
                        320.0
                    } else {
                        500.0
                    };
                    assert!(
                        (center - expected).abs() < 0.5,
                        "transport drift: {center} != {expected}; audio={has_audio}, compact={compact}"
                    );
                    let play_ink_centroid = play_glyph.absolute_position().x
                        + play_glyph.size().width * triangle_center;
                    assert!(
                        (play_ink_centroid - center).abs() < 0.5,
                        "The triangle's filled area must look centered, not only its SVG box"
                    );
                    app.set_paused(false);
                    flush();
                    let pause = button(&app, "Pause");
                    assert_eq!(pause.absolute_position(), play.absolute_position());
                    assert_eq!(pause.size(), play.size());
                    let pause_glyph = descendant(&pause, "Tool::glyph");
                    assert!(
                        (pause_glyph.absolute_position().x + pause_glyph.size().width / 2.0
                            - center)
                            .abs()
                            < 0.5
                    );
                    app.set_paused(true);
                }
            }
        }
    }
}

#[test]
fn music_mode_transport_has_its_own_center_and_disjoint_utility_buttons() {
    let app = player(0);
    app.global::<riina_ui::PlayerMusicModeState>()
        .set_music_mode(true);
    app.global::<riina_ui::PlayerControlsState>()
        .set_controls_visible(true);
    app.global::<riina_ui::PlayerMusicModeState>()
        .set_music_mode_show_album_art(true);
    app.window().set_size(LogicalSize::new(300.0, 390.0));
    for dark in [false, true] {
        app.global::<riina_ui::PlayerAppearance>()
            .set_dark_theme(dark);
        for paused in [true, false] {
            app.set_paused(paused);
            flush();
            let label = if paused { "Play" } else { "Pause" };
            let play = button(&app, label);
            let center = play.absolute_position().x + play.size().width / 2.0;
            assert!((center - 152.0).abs() < 0.5);
            assert!((play.size().width - 28.0).abs() < 0.5);
            let glyph = descendant(&play, "Tool::glyph");
            let ink_center = glyph.absolute_position().x
                + glyph.size().width * if paused { 9.166_667 / 24.0 } else { 0.5 };
            assert!((ink_center - center).abs() < 0.5);
            let mut previous_right = 0.0;
            for label in [
                "Volume",
                "Previous media",
                label,
                "Next media",
                "Show playlist",
                "Hide album art",
            ] {
                let control = button(&app, label);
                let position = control.absolute_position();
                let size = control.size();
                assert!(position.x >= previous_right && position.x + size.width <= 300.0);
                assert!(
                    (position.y + size.height / 2.0
                        - play.absolute_position().y
                        - play.size().height / 2.0)
                        .abs()
                        < 0.5
                );
                previous_right = position.x + size.width;
            }
        }
    }
}

#[test]
fn first_timeline_pointer_press_seeks_instead_of_only_focusing() {
    let app = player(0);
    app.global::<riina_ui::PlaybackTimelineState>()
        .set_duration(60.0);
    app.global::<riina_ui::PlaybackTimelineState>()
        .set_seekable(true);
    app.global::<riina_ui::PlayerControlsState>()
        .set_controls_visible(true);
    let seeks = Rc::new(RefCell::new(Vec::new()));
    let recorded = seeks.clone();
    app.global::<riina_ui::PlayerControlActions>()
        .on_seek_timeline(move |value| recorded.borrow_mut().push(value));
    flush();
    focus(&app, &field(&app, "Playback position"));
    assert_eq!(seeks.borrow().len(), 1);
    assert!((seeks.borrow()[0] - 0.5).abs() < 0.01);
}

#[test]
fn narrow_controller_keeps_actions_disjoint_and_centers_when_symmetric_space_fits() {
    let app = player(0);
    app.set_paused(true);
    app.global::<riina_ui::PlayerControlsState>()
        .set_controls_visible(true);
    for width in [200.0, 285.0, 340.0, 360.0, 380.0, 400.0, 440.0] {
        app.window().set_size(LogicalSize::new(width, 600.0));
        flush();
        let play = button(&app, "Play");
        let mut previous_right = play.absolute_position().x + play.size().width;
        for name in [
            "Show plugins panel",
            "Toggle Picture-in-Picture",
            "Playlist and chapters",
            "Quick Settings",
        ] {
            let action = button(&app, name);
            let pos = action.absolute_position();
            let size = action.size();
            assert!(
                pos.x >= previous_right && pos.x + size.width <= width + 0.5,
                "{name} clips or overlaps at {width}: {pos:?} {size:?}"
            );
            previous_right = pos.x + size.width;
        }
        if [285.0, 360.0, 380.0, 400.0, 440.0].contains(&width) {
            assert!(
                (play.absolute_position().x + play.size().width / 2.0 - width / 2.0).abs() < 0.5,
                "Play should remain centered at {width}"
            );
        }
    }
}
