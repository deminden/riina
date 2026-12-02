use super::{Entry, Target, client};
use crate::PlayerWindow;
use riina_ui::{PlayerMenuActions, PlayerMenuCatalog, PlayerMenuItem};
use slint::{ComponentHandle, LogicalPosition, PlatformError, SharedString};
use std::rc::Rc;

#[cfg(test)]
mod edit_tests;

pub(crate) fn new_player() -> Result<PlayerWindow, PlatformError> {
    let (app, source) = PlayerMenuCatalog::new_player()?;
    let source = Rc::new(source);
    let window = app.as_weak();
    app.on_open_player_menu(move |family, x, y| {
        let Some(app) = window.upgrade() else {
            return;
        };
        client::dismiss(&app);
        app.global::<PlayerMenuActions>()
            .set_edit_menu_state(crate::platform::text_edit::menu_state(&app));
        app.set_snapshot_menu_shortcuts(true);
        let items = usize::try_from(family)
            .map_or_else(|_| source.items(), |family| source.items_in_family(family));
        app.set_snapshot_menu_shortcuts(false);
        if items.is_empty() {
            app.global::<PlayerMenuActions>()
                .set_edit_menu_state(Default::default());
            return;
        }
        let entries = items.into_iter().map(project).collect();
        let source = source.clone();
        client::show_player_menu(
            &app,
            LogicalPosition::new(x, y),
            family,
            entries,
            move |id| {
                source.activate(id);
            },
        );
    });
    Ok(app)
}

fn project(item: PlayerMenuItem) -> Entry<SharedString> {
    if item.separator {
        return Entry::Separator;
    }
    let target = if item.children.is_empty() {
        Target::Action(item.id)
    } else {
        Target::Submenu(item.children.into_iter().map(project).collect())
    };
    Entry::Item {
        title: item.title.to_string(),
        shortcut: item.shortcut,
        enabled: item.enabled,
        checkable: item.checkable,
        checked: item.checked,
        target,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_ui::{
        PlayerMenuActions, PlaylistPluginPopupState, PlaylistPopupInput, PlaylistPopupPanel,
    };
    use slint::{
        LogicalSize, Model,
        platform::{Key, PointerEventButton, WindowEvent},
    };
    use std::cell::Cell;

    #[test]
    fn reflection_menu_checks_follow_playback_after_activation()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let (app, menu) = PlayerMenuCatalog::new_player()?;
        slint::select_bundled_translation("en")?;
        app.set_loaded(true);
        app.set_reflection_known(true);

        let requested = Rc::new(Cell::new(None));
        let actions = requested.clone();
        app.global::<PlayerMenuActions>()
            .on_toggle_video_reflection(move |horizontal| actions.set(Some(horizontal)));
        let reflections = || -> Result<Vec<PlayerMenuItem>, Box<dyn std::error::Error>> {
            let video = menu.items().into_iter().find(|item| item.title == "Video");
            let flip = video
                .and_then(|video| video.children.into_iter().find(|item| item.title == "Flip"));
            Ok(flip.ok_or("Missing Flip menu")?.children)
        };
        let checked = || -> Result<Vec<bool>, Box<dyn std::error::Error>> {
            let rows = reflections()?;
            assert!(rows.iter().all(|row| row.enabled && row.checkable));
            Ok(rows.iter().map(|row| row.checked).collect())
        };

        let rows = reflections()?;
        assert_eq!(rows[0].title, "Horizontal (Mirror)");
        assert_eq!(rows[1].title, "Vertical (Flip)");
        assert_eq!(checked()?, [false, false]);
        menu.activate(reflections()?[0].id.clone());
        assert_eq!(requested.take(), Some(true));
        assert_eq!(checked()?, [false, false]);

        app.set_video_mirrored(true);
        assert_eq!(checked()?, [true, false]);
        menu.activate(reflections()?[1].id.clone());
        assert_eq!(requested.take(), Some(false));
        assert_eq!(checked()?, [true, false]);

        app.set_video_flipped(true);
        assert_eq!(checked()?, [true, true]);
        menu.activate(reflections()?[0].id.clone());
        assert_eq!(requested.take(), Some(true));
        assert_eq!(checked()?, [true, true]);
        app.set_video_mirrored(false);
        assert_eq!(checked()?, [false, true]);
        Ok(())
    }

    #[test]
    fn music_mode_menu_remains_reachable_without_reserving_a_strip()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let app = new_player()?;
        slint::select_bundled_translation("en")?;
        app.set_loaded(true);
        let music = app.global::<riina_ui::PlayerMusicModeState>();
        music.set_music_mode(true);
        music.set_music_mode_show_album_art(false);
        app.window().set_size(LogicalSize::new(300.0, 72.0));
        app.show()?;
        slint::platform::update_timers_and_animations();
        assert_eq!(app.get_window_height(), 72.0);
        let menu = app.global::<PlaylistPluginPopupState>();
        assert!(!menu.get_shown());
        let press = |text: slint::SharedString| {
            app.window()
                .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            app.window()
                .dispatch_event(WindowEvent::KeyReleased { text });
            slint::platform::update_timers_and_animations();
        };
        press(Key::F10.into());
        assert!(menu.get_shown());
        assert!(
            menu.get_panels()
                .row_data(0)
                .is_some_and(|panel| { panel.rows.iter().any(|row| row.title == "Playback") })
        );
        press(Key::Escape.into());
        assert!(!menu.get_shown());

        let position = LogicalPosition::new(36.0, 12.0);
        let button = PointerEventButton::Left;
        app.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        app.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        app.window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        slint::platform::update_timers_and_animations();
        assert!(menu.get_shown(), "the compact menu accepts pointer input");
        app.hide()?;
        Ok(())
    }

    #[test]
    fn fullscreen_menu_reveals_at_the_top_edge_without_resizing_playback()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let app = new_player()?;
        app.set_loaded(true);
        app.set_player_menu_labels(slint::ModelRc::new(slint::VecModel::from(vec![
            "Playback controls and options".into(),
            "Video controls and options".into(),
        ])));
        app.window().set_size(LogicalSize::new(280.0, 200.0));
        app.show()?;
        slint::platform::update_timers_and_animations();
        assert_eq!(app.get_window_height(), 160.0);

        app.set_fullscreen(true);
        slint::platform::update_timers_and_animations();
        assert_eq!(app.get_window_height(), 200.0);
        assert!(!app.get_compact_menu_visible());

        let move_pointer = |x, y| {
            app.window().dispatch_event(WindowEvent::PointerMoved {
                position: LogicalPosition::new(x, y),
            });
            slint::platform::update_timers_and_animations();
        };
        move_pointer(32.0, 1.0);
        assert!(app.get_compact_menu_visible());
        move_pointer(32.0, 20.0);
        assert!(app.get_compact_menu_visible());
        assert_eq!(app.get_window_height(), 200.0);
        move_pointer(32.0, 80.0);
        assert!(!app.get_compact_menu_visible());

        let menu = app.global::<PlaylistPluginPopupState>();
        let text = slint::SharedString::from(Key::F10);
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
        slint::platform::update_timers_and_animations();
        assert!(menu.get_shown());
        assert_eq!(app.get_window_height(), 200.0);
        app.hide()?;
        Ok(())
    }

    #[test]
    fn compact_bar_keeps_nested_commands_in_a_scrollable_client()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let app = new_player()?;
        slint::select_bundled_translation("en")?;
        app.window().set_size(LogicalSize::new(320.0, 180.0));
        app.set_loaded(true);
        let opened = Rc::new(Cell::new(0));
        let calls = opened.clone();
        app.global::<PlayerMenuActions>()
            .on_open_video_filters(move || calls.set(calls.get() + 1));
        app.show()?;
        slint::platform::update_timers_and_animations();
        assert!(
            app.get_compact_menu_visible(),
            "Compact bar stayed hidden with {} captions and client size {:?}",
            app.get_player_menu_labels().row_count(),
            app.window().size(),
        );
        let click = |x, y| {
            let position = LogicalPosition::new(x, y);
            let button = PointerEventButton::Left;
            app.window()
                .dispatch_event(WindowEvent::PointerPressed { position, button });
            app.window()
                .dispatch_event(WindowEvent::PointerReleased { position, button });
            slint::platform::update_timers_and_animations();
        };
        let popup = app.global::<PlaylistPluginPopupState>();
        let text = slint::SharedString::from(Key::F10);
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        assert!(!popup.get_shown());
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
        slint::platform::update_timers_and_animations();
        assert!(popup.get_shown(), "F10 opened the windowed compact menu");
        let panel = |index| {
            popup
                .get_panels()
                .row_data(index)
                .ok_or("Missing menu panel")
        };
        let choose = |parent: i32, title: &str| -> Result<(), Box<dyn std::error::Error>> {
            let group = panel(usize::try_from(parent)?)?;
            let index = group
                .rows
                .iter()
                .position(|row| row.title == title)
                .ok_or("Missing menu item")?;
            popup.invoke_input(
                PlaylistPopupInput::Choose,
                parent,
                i32::try_from(index)?,
                44.0,
            );
            slint::platform::update_timers_and_animations();
            Ok(())
        };
        let assert_bounds = |panel: &PlaylistPopupPanel| {
            assert!(panel.bounds.x >= 0.0 && panel.bounds.y >= 0.0);
            assert!(panel.bounds.x + panel.bounds.width <= 320.0);
            assert!(panel.bounds.y + panel.bounds.height <= 180.0);
        };
        let top = panel(0)?;
        assert_bounds(&top);
        assert_eq!(top.rows.row_count(), 10);
        assert!(top.content_height > top.bounds.height);
        choose(0, "Video")?;
        let video = panel(1)?;
        assert_bounds(&video);
        app.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::LeftArrow.into(),
        });
        app.window().dispatch_event(WindowEvent::KeyReleased {
            text: Key::LeftArrow.into(),
        });
        assert_eq!(popup.get_panels().row_count(), 1);
        choose(0, "Video")?;
        let filters = panel(1)?
            .rows
            .iter()
            .find(|row| row.title == "Video Filters…")
            .ok_or("Missing Video Filters")?;
        assert!(!filters.shortcut.is_empty());
        choose(1, "Video Filters…")?;
        assert_eq!(opened.get(), 1);
        assert!(!popup.get_shown());
        click(28.0, 20.0);
        assert!(popup.get_shown());
        let clicked = panel(0)?.bounds;
        assert_eq!((clicked.x, clicked.y), (top.bounds.x, top.bounds.y));
        app.window().set_size(LogicalSize::new(1080.0, 660.0));
        slint::platform::update_timers_and_animations();
        assert!(!popup.get_shown());
        assert!(!app.get_compact_menu_visible());
        app.hide()?;
        Ok(())
    }

    #[test]
    fn short_wide_player_scrolls_families_and_switches_on_hover()
    -> Result<(), Box<dyn std::error::Error>> {
        use i_slint_backend_testing::ElementHandle;

        i_slint_backend_testing::init_no_event_loop();
        let app = new_player()?;
        slint::select_bundled_translation("en")?;
        app.window().set_size(LogicalSize::new(1070.0, 180.0));
        app.set_loaded(true);
        app.set_saved_video_filter_rows(slint::ModelRc::new(slint::VecModel::from(vec![
            riina_ui::SavedFilterMenuRow {
                label: "Fixture flip".into(),
                selected: true,
                ..Default::default()
            },
        ])));
        let opened = Rc::new(Cell::new(false));
        let observed = opened.clone();
        app.global::<PlayerMenuActions>()
            .on_open_video_filters(move || observed.set(true));
        app.show()?;
        slint::platform::update_timers_and_animations();
        assert!(!app.get_compact_menu_visible());

        let center = |label: &str| {
            let item = ElementHandle::find_by_accessible_label(&app, label).next()?;
            let position = item.absolute_position();
            let size = item.size();
            Some(LogicalPosition::new(
                position.x + size.width / 2.0,
                position.y + size.height / 2.0,
            ))
        };
        let video = center("Video").ok_or("Missing Video family")?;
        let file = center("File").ok_or("Missing File family")?;
        assert!((0.0..40.0).contains(&video.y) && (0.0..40.0).contains(&file.y));
        let click = |position| {
            let button = PointerEventButton::Left;
            app.window()
                .dispatch_event(WindowEvent::PointerPressed { position, button });
            app.window()
                .dispatch_event(WindowEvent::PointerReleased { position, button });
            slint::platform::update_timers_and_animations();
        };
        let press = |key: Key| {
            app.window()
                .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
            app.window()
                .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
            slint::platform::update_timers_and_animations();
        };
        click(video);
        let popup = app.global::<PlaylistPluginPopupState>();
        assert_eq!(popup.get_player_menu_family(), 4);
        let panel = || popup.get_panels().row_data(0).ok_or("Missing menu panel");
        let video_menu = panel()?;
        assert!(video_menu.content_height > video_menu.bounds.height);
        assert!(
            video_menu.bounds.y >= 40.0 && video_menu.bounds.y + video_menu.bounds.height <= 180.0
        );
        press(Key::End);
        let last = panel()?;
        assert!(last.reveal >= last.bounds.height);
        assert!(
            last.rows
                .iter()
                .any(|row| row.highlighted && row.title == "Saved Video Filters")
        );
        press(Key::End);
        assert_ne!(panel()?.reveal_serial, last.reveal_serial);
        press(Key::RightArrow);
        let saved = popup
            .get_panels()
            .row_data(1)
            .ok_or("Missing saved filters submenu")?;
        assert!(saved.bounds.x >= last.bounds.x + last.bounds.width);
        assert!(!saved.back);
        let preset = saved.rows.row_data(0).ok_or("Missing fixture preset")?;
        assert_eq!(preset.title, "Fixture flip");
        assert!(preset.checked);
        press(Key::LeftArrow);
        press(Key::UpArrow);
        press(Key::Return);
        assert!(opened.get());
        assert!(!popup.get_shown());

        click(video);
        app.window()
            .dispatch_event(WindowEvent::PointerMoved { position: file });
        slint::platform::update_timers_and_animations();
        assert_eq!(popup.get_player_menu_family(), 1);
        assert!(
            panel()?
                .rows
                .iter()
                .any(|row| row.title == "Playback History")
        );
        click(file);
        assert!(!popup.get_shown());
        click(video);
        press(Key::Escape);
        assert!(!popup.get_shown());
        app.hide()?;
        Ok(())
    }
}
