//! Category and Layout navigation, focus and control geometry.
use super::*;

#[test]
fn category_arrows_home_end_keep_focus_and_do_not_reach_playback() {
    let app = player(1);
    connect_settings_tabs(&app);
    let playback_keys = Rc::new(std::cell::Cell::new(0));
    let received = playback_keys.clone();
    app.global::<riina_ui::PlayerControlActions>()
        .on_dispatch_key_binding(move |_, _, _, _, _, _| {
            received.set(received.get() + 1);
            false
        });
    tab(&app, "Video").invoke_accessible_default_action();
    flush();
    assert_eq!(app.global::<PlayerSidebarState>().get_sidebar(), 6);
    assert_eq!(tab(&app, "Video").accessible_item_selected(), Some(true));
    assert_eq!(tab(&app, "Audio").accessible_item_selected(), Some(false));
    key(&app, Key::RightArrow);
    assert_eq!(app.global::<PlayerSidebarState>().get_sidebar(), 1);
    for (pressed, pane, label) in [
        (Key::LeftArrow, 6, "Video"),
        (Key::LeftArrow, 5, "Layout"),
        (Key::LeftArrow, 5, "Layout"),
        (Key::End, 2, "Subtitles"),
        (Key::RightArrow, 2, "Subtitles"),
        (Key::Home, 5, "Layout"),
        (Key::RightArrow, 6, "Video"),
        (Key::RightArrow, 1, "Audio"),
    ] {
        key(&app, pressed);
        assert_eq!(
            app.global::<riina_ui::PlayerSidebarState>().get_sidebar(),
            pane
        );
        assert_eq!(tab(&app, label).accessible_item_selected(), Some(true));
    }
    key(&app, " ");
    assert_eq!(
        app.global::<riina_ui::PlayerSidebarState>().get_sidebar(),
        1
    );
    assert_eq!(playback_keys.get(), 0);
}

#[test]
fn tab_leaves_the_category_group_for_the_page_in_one_step() {
    let app = player(1);
    connect_settings_tabs(&app);
    let browsed = Rc::new(std::cell::Cell::new(0));
    let count = browsed.clone();
    app.global::<PlayerMenuActions>()
        .on_browse_files(move |pane| {
            assert_eq!(pane, 1);
            count.set(count.get() + 1);
        });
    focus(&app, &tab(&app, "Audio"));
    key(&app, Key::Tab);
    key(&app, Key::Return);
    assert_eq!(
        browsed.get(),
        1,
        "Inactive categories must not add Tab stops"
    );
}

#[test]
fn layout_theme_uses_one_keyboard_stop_and_owns_unmodified_navigation() {
    let app = player(5);
    let appearance = app.global::<riina_ui::PlayerAppearance>();
    appearance.set_appearance_mode(2);
    let mut shortcuts = vec![MenuShortcutRow::default(); 4];
    shortcuts[0].shortcut = slint::Keys::from_parts(["Space"]).unwrap();
    shortcuts[2].shortcut = slint::Keys::from_parts(["Control", "RightArrow"]).unwrap();
    shortcuts[3].shortcut = slint::Keys::from_parts(["LeftArrow"]).unwrap();
    app.set_menu_shortcuts(slint::ModelRc::new(slint::VecModel::from(shortcuts)));
    let menu_calls = Rc::new(RefCell::new(Vec::new()));
    let received = menu_calls.clone();
    app.global::<PlayerMenuActions>()
        .on_seek_relative(move |seconds| received.borrow_mut().push(seconds));
    let received = menu_calls.clone();
    app.global::<PlayerMenuActions>()
        .on_toggle_pause(move || received.borrow_mut().push(0.0));
    let playback_keys = Rc::new(std::cell::Cell::new(0));
    let received = playback_keys.clone();
    let profile = menu_calls.clone();
    app.global::<riina_ui::PlayerControlActions>()
        .on_dispatch_key_binding(move |text, control, _, _, _, _| {
            let right: slint::SharedString = Key::RightArrow.into();
            if control && text == right {
                profile.borrow_mut().push(5.0);
                return true;
            }
            let left: slint::SharedString = Key::LeftArrow.into();
            if !control && text == left {
                profile.borrow_mut().push(-5.0);
                return true;
            }
            received.set(received.get() + 1);
            false
        });
    focus(&app, &tab(&app, "Layout"));
    key(&app, Key::Tab);
    playback_keys.set(0);
    for (pressed, expected) in [
        (Key::LeftArrow, 1),
        (Key::Home, 0),
        (Key::RightArrow, 1),
        (Key::End, 2),
        (Key::RightArrow, 2),
        (Key::LeftArrow, 1),
    ] {
        key(&app, pressed);
        assert_eq!(appearance.get_appearance_mode(), expected);
    }
    assert_eq!(playback_keys.get(), 0);
    assert!(menu_calls.borrow().is_empty());
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    key(&app, Key::RightArrow);
    app.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    assert_eq!(&*menu_calls.borrow(), &[5.0]);
    let initial = appearance.get_liquid_glass_osd();
    key(&app, Key::Tab);
    key(&app, " ");
    assert_ne!(appearance.get_liquid_glass_osd(), initial);
    assert_eq!(appearance.get_appearance_mode(), 1);
    key(&app, Key::Backtab);
    playback_keys.set(0);
    key(&app, Key::Home);
    assert_eq!(appearance.get_appearance_mode(), 0);
    assert_eq!(playback_keys.get(), 0);
    assert_eq!(&*menu_calls.borrow(), &[5.0]);
    app.invoke_focus_player();
    key(&app, Key::LeftArrow);
    assert_eq!(&*menu_calls.borrow(), &[5.0, -5.0]);
}

#[test]
fn layout_tab_reveals_lower_switches_in_both_narrow_sidebar_positions() {
    let app = player(5);
    app.window().set_size(LogicalSize::new(285.0, 310.0));
    let sidebar = app.global::<riina_ui::PlayerSidebarState>();
    for leading in [false, true] {
        sidebar.set_settings_at_leading(leading);
        sidebar.set_sidebar(if leading { 0 } else { 5 });
        sidebar.set_leading_sidebar(if leading { 5 } else { 0 });
        flush();
        let viewport =
            ElementHandle::find_by_element_id(&app, "PlayerSidebarContent::layout-scroll")
                .next()
                .unwrap();
        assert!(
            ElementHandle::find_by_accessible_label(&app, "Plugins on leading side")
                .next()
                .is_none_or(|row| row.absolute_position().y > 310.0)
        );
        focus(&app, &tab(&app, "Layout"));
        // The leading header places its Close button after the categories.
        for _ in 0..(13 + usize::from(leading)) {
            key(&app, Key::Tab);
        }
        let lower = field(&app, "Plugins on leading side");
        let position = lower.absolute_position();
        let lower_size = lower.size();
        let top = viewport.absolute_position().y;
        let right = viewport.absolute_position().x + viewport.size().width;
        assert!(
            position.y >= top && position.y + lower_size.height <= 310.0,
            "Layout did not reveal the focused row at {position:?}"
        );
        assert!(
            position.x + lower_size.width <= right + 0.5,
            "The focused switch remained clipped at {position:?}"
        );
        let initial = sidebar.get_plugins_at_leading();
        key(&app, " ");
        assert_ne!(sidebar.get_plugins_at_leading(), initial);
    }
}

#[test]
fn layout_side_choice_retains_keyboard_focus_after_moving() {
    let app = player(5);
    app.window().set_size(LogicalSize::new(285.0, 900.0));
    let moves = Rc::new(std::cell::Cell::new(0));
    let received = moves.clone();
    let weak = app.as_weak();
    app.on_layout_settings_changed(move || {
        let Some(app) = weak.upgrade() else { return };
        let sidebar = app.global::<PlayerSidebarState>();
        received.set(received.get() + 1);
        if sidebar.get_settings_at_leading() {
            sidebar.set_sidebar(0);
            sidebar.set_leading_sidebar(5);
        } else {
            sidebar.set_leading_sidebar(0);
            sidebar.set_sidebar(5);
        }
    });
    let sidebar = app.global::<PlayerSidebarState>();
    flush();
    field(&app, "Settings on leading side").invoke_accessible_default_action();
    app.window().set_size(LogicalSize::new(285.0, 310.0));
    flush();
    for (leading, same_side, other_side) in [
        (true, Key::LeftArrow, Key::RightArrow),
        (false, Key::RightArrow, Key::LeftArrow),
    ] {
        let viewport =
            ElementHandle::find_by_element_id(&app, "PlayerSidebarContent::layout-scroll")
                .next()
                .unwrap();
        assert!(viewport.size().height > 0.0);
        i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
        flush();
        assert!(!sidebar.get_restore_settings_side_focus());
        assert_eq!(sidebar.get_settings_at_leading(), leading);
        assert_eq!(sidebar.get_leading_sidebar(), if leading { 5 } else { 0 });
        let choice = field(&app, "Settings on leading side");
        assert!(choice.absolute_position().y + choice.size().height <= 310.0);

        app.set_fullscreen(true);
        app.window().set_size(LogicalSize::new(720.0, 900.0));
        flush();
        let fullscreen_choice = field(&app, "Settings on leading side");
        assert!(fullscreen_choice.absolute_position().y > 310.0);

        app.set_fullscreen(false);
        app.window().set_size(LogicalSize::new(285.0, 310.0));
        assert!(viewport.size().height > 0.0);
        flush();
        let restored = field(&app, "Settings on leading side");
        assert!(
            restored.absolute_position().y + restored.size().height <= 310.0,
            "The focused Layout choice was clipped after fullscreen on the leading={leading} side"
        );

        let previous = moves.get();
        key(&app, same_side);
        assert_eq!(moves.get(), previous);
        key(&app, other_side);
        assert_eq!(moves.get(), previous + 1);
    }
    assert!(sidebar.get_settings_at_leading());
}

#[test]
fn narrow_category_buttons_remain_inside_both_sidebar_headers() {
    let app = player(1);
    connect_settings_tabs(&app);
    for leading in [false, true] {
        app.global::<riina_ui::PlayerSidebarState>()
            .set_settings_at_leading(leading);
        app.global::<riina_ui::PlayerSidebarState>()
            .set_sidebar(if leading { 0 } else { 1 });
        app.global::<riina_ui::PlayerSidebarState>()
            .set_leading_sidebar(if leading { 1 } else { 0 });
        for compact in [false, true] {
            app.global::<riina_ui::PlayerAppearance>()
                .set_compact_ui(compact);
            for width in [285.0, 320.0, 440.0, 960.0] {
                app.window().set_size(LogicalSize::new(width, 600.0));
                flush();
                let close = button(&app, "Close sidebar");
                let close_x = close.absolute_position().x;
                let close_right = close_x + close.size().width;
                for label in ["Layout", "Video", "Audio", "Subtitles"] {
                    let tab = tab(&app, label);
                    let pos = tab.absolute_position();
                    let size = tab.size();
                    assert!(size.width >= 28.0 && size.height >= 24.0);
                    assert!(
                        pos.x >= 0.0 && pos.x + size.width <= width + 0.5,
                        "{label} clipped at width {width}, leading={leading}, compact={compact}: {pos:?} {size:?}"
                    );
                    assert!(
                        pos.x + size.width <= close_x || pos.x >= close_right,
                        "Category overlaps close control"
                    );
                }
                focus(&app, &tab(&app, "Audio"));
                key(&app, Key::End);
                assert_eq!(
                    if leading {
                        app.global::<riina_ui::PlayerSidebarState>()
                            .get_leading_sidebar()
                    } else {
                        app.global::<riina_ui::PlayerSidebarState>().get_sidebar()
                    },
                    2
                );
                key(&app, Key::Home);
                key(&app, Key::RightArrow);
                key(&app, Key::RightArrow);
            }
        }
    }
}

#[test]
fn theme_segments_fit_their_rail_and_keep_selection_after_palette_changes() {
    let app = player(5);
    for compact in [false, true] {
        app.global::<riina_ui::PlayerAppearance>()
            .set_compact_ui(compact);
        for width in [320.0, 960.0] {
            app.window().set_size(LogicalSize::new(width, 900.0));
            for (mode, label) in [(0, "Dark"), (1, "Light"), (2, "Auto"), (0, "Dark")] {
                let segment = button(&app, label);
                // At narrow widths this row is horizontally scrollable; test
                // its selection independently of the clipped pointer viewport.
                if width < 400.0 {
                    segment.invoke_accessible_default_action();
                    flush();
                } else {
                    focus(&app, &segment);
                }
                assert_eq!(
                    app.global::<riina_ui::PlayerAppearance>()
                        .get_appearance_mode(),
                    mode
                );
                app.global::<riina_ui::PlayerAppearance>()
                    .set_dark_theme(mode != 1);
                flush();
                let top = button(&app, "Dark").absolute_position().y;
                for (index, name) in ["Dark", "Light", "Auto"].iter().enumerate() {
                    let item = button(&app, name);
                    assert!(
                        (item.size().height - 20.0).abs() < 0.5,
                        "{name} must fit inside its 24 point rail with two point insets: {:?}",
                        item.size()
                    );
                    assert!((item.absolute_position().y - top).abs() < 0.5);
                    assert_eq!(
                        item.accessible_item_selected(),
                        Some(index == mode as usize)
                    );
                }
            }
        }
    }
}

#[test]
fn controller_layout_tiles_keep_centered_reference_frames_and_even_gaps() {
    let app = player(5);
    for compact in [false, true] {
        app.global::<riina_ui::PlayerAppearance>()
            .set_compact_ui(compact);
        for width in [285.0_f32, 320.0, 960.0] {
            app.window().set_size(LogicalSize::new(width, 900.0));
            for mode in [0, 1, 2] {
                app.global::<riina_ui::PlayerAppearance>()
                    .set_appearance_mode(mode);
                app.global::<riina_ui::PlayerAppearance>()
                    .set_dark_theme(mode != 1);
                flush();
                let mut previous_right: Option<f32> = None;
                let first = button(&app, "Floating").absolute_position();
                for name in ["Floating", "Top", "Bottom"] {
                    let tile = button(&app, name);
                    let position = tile.absolute_position();
                    let size = tile.size();
                    assert!(
                        (size.width - 66.0).abs() < 0.5,
                        "{name} frame at {width}, compact={compact}: {size:?}"
                    );
                    assert!((size.height - 74.0).abs() < 0.5);
                    assert!((position.y - first.y).abs() < 0.5);
                    if let Some(right) = previous_right {
                        assert!((position.x - right - 8.0).abs() < 0.5);
                    }
                    previous_right = Some(position.x + size.width);
                    let preview = descendant(&tile, "LayoutChoice::preview");
                    assert!(
                        (preview.absolute_position().x + preview.size().width / 2.0
                            - position.x
                            - size.width / 2.0)
                            .abs()
                            < 0.5
                    );
                }
                // The narrow pane scrolls a 300-point page; compare against its
                // content center, not the portion currently inside the viewport.
                let sidebar_width = 360.0_f32.min(width * 0.8);
                let expected =
                    width - sidebar_width + 10.0 + (sidebar_width - 20.0).max(300.0) / 2.0;
                assert!(((first.x + previous_right.unwrap()) / 2.0 - expected).abs() < 0.5);
            }
        }
    }
}

#[test]
fn layout_rows_align_symbols_switches_and_section_rules_with_their_captions() {
    let app = player(5);
    fn center_y(element: &ElementHandle) -> f32 {
        element.absolute_position().y + element.size().height / 2.0
    }
    for compact in [false, true] {
        app.global::<riina_ui::PlayerAppearance>()
            .set_compact_ui(compact);
        flush();
        for component in [
            "SidebarPositionToggle",
            "SidebarSideChoice",
            "SidebarSectionTitle",
        ] {
            let rows: Vec<_> = ElementHandle::find_by_element_type_name(&app, component).collect();
            assert!(!rows.is_empty(), "Missing Layout component: {component}");
            for row in rows {
                let caption = descendant(&row, &format!("{component}::caption"));
                let parts = if component == "SidebarSectionTitle" {
                    ["leading-rule", "trailing-rule"]
                } else {
                    ["symbol", "switch-track"]
                };
                for part in parts {
                    let item = descendant(&row, &format!("{component}::{part}"));
                    if component == "SidebarSectionTitle" {
                        assert!(item.size().width > 20.0, "Section rules must span the page");
                    }
                    assert!(
                        (center_y(&item) - center_y(&caption)).abs() < 0.5,
                        "{component} {part} is not aligned with its label"
                    );
                }
            }
        }
        let icon = ElementHandle::find_by_element_id(&app, "LayoutSidebarPage::theme-symbol")
            .next()
            .unwrap();
        let label = ElementHandle::find_by_element_id(&app, "LayoutSidebarPage::theme-caption")
            .next()
            .unwrap();
        assert!((center_y(&icon) - center_y(&label)).abs() < 0.5);
    }
}
