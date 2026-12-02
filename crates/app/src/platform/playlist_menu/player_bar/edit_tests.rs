use super::{PlayerWindow, new_player};
use i_slint_backend_testing::ElementHandle;
use riina_ui::{
    ApplicationMenuText, CatalogRow, PlayerCatalogState, PlayerPreferences, PlayerSidebarActions,
    PlayerSidebarState, PlaylistEdit, PlaylistInteraction, PlaylistPluginPopupState,
    PlaylistPopupInput, QuickSettingsEdit,
};
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize, Model, ModelRc, VecModel,
    platform::{Key, PointerEventButton, WindowEvent},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn click(app: &PlayerWindow, position: LogicalPosition) {
    let button = PointerEventButton::Left;
    app.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    app.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    slint::platform::update_timers_and_animations();
}

fn open_edit_menu(app: &PlayerWindow) {
    let title = app.global::<ApplicationMenuText>().get_edit_title();
    let family = app
        .get_player_menu_labels()
        .iter()
        .position(|name| name == title)
        .unwrap();
    app.invoke_open_player_menu(i32::try_from(family).unwrap(), 120.0, 38.0);
    slint::platform::update_timers_and_animations();
}

fn choose_edit(app: &PlayerWindow, title: &str) {
    let popup = app.global::<PlaylistPluginPopupState>();
    let rows = popup.get_panels().row_data(0).unwrap().rows;
    let row = rows
        .iter()
        .position(|item| item.title == title && item.enabled)
        .unwrap();
    popup.invoke_input(
        PlaylistPopupInput::Choose,
        0,
        i32::try_from(row).unwrap(),
        44.0,
    );
    slint::platform::update_timers_and_animations();
}

#[test]
fn edit_menu_keeps_quick_settings_drafts_until_the_user_submits() {
    i_slint_backend_testing::init_no_event_loop();
    let app = new_player().unwrap();
    slint::select_bundled_translation("en").unwrap();
    app.window().set_size(LogicalSize::new(1000.0, 800.0));
    app.set_loaded(true);
    app.global::<PlayerPreferences>()
        .set_disable_animations(true);
    let sidebar = app.global::<PlayerSidebarState>();
    sidebar.set_sidebar(6);
    crate::platform::text_edit::install_player_menu(&app);
    let submitted = Rc::new(RefCell::new(Vec::new()));
    let observed = submitted.clone();
    app.global::<PlayerSidebarActions>()
        .on_set_speed_text(move |draft| {
            observed.borrow_mut().push(draft.clone());
            QuickSettingsEdit {
                accepted: true,
                display_text: draft,
            }
        });

    app.show().unwrap();
    slint::platform::update_timers_and_animations();
    let field = ElementHandle::find_by_accessible_label(&app, "Custom playback speed")
        .find(|item| item.size().height > 0.0)
        .unwrap();
    let origin = field.absolute_position();
    click(
        &app,
        LogicalPosition::new(
            origin.x + field.size().width / 2.0,
            origin.y + field.size().height / 2.0,
        ),
    );
    assert!(sidebar.get_quick_settings_input_focused());
    field.set_accessible_value("1.5");

    let popup = app.global::<PlaylistPluginPopupState>();
    let open = || {
        open_edit_menu(&app);
        assert!(popup.get_shown());
        assert!(submitted.borrow().is_empty());
    };
    let edit = |title| {
        open();
        choose_edit(&app, title);
        assert!(sidebar.get_quick_settings_input_focused());
        assert!(submitted.borrow().is_empty());
    };
    edit("Select All");
    edit("Cut");
    assert_eq!(field.accessible_value().as_deref(), Some(""));
    edit("Paste");
    assert_eq!(field.accessible_value().as_deref(), Some("1.5"));
    open();
    popup.invoke_input(PlaylistPopupInput::Dismiss, 0, 0, 0.0);
    slint::platform::update_timers_and_animations();
    assert_eq!(field.accessible_value().as_deref(), Some("1.5"));
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Return.into(),
    });
    slint::platform::update_timers_and_animations();
    assert_eq!(
        submitted.borrow().as_slice(),
        [slint::SharedString::from("1.5")]
    );
    app.hide().unwrap();
}

#[test]
fn edit_menu_restores_the_playlist_target_before_dispatch() {
    i_slint_backend_testing::init_no_event_loop();
    let app = new_player().unwrap();
    riina_ui::bind_playlist_viewports(&app);
    slint::select_bundled_translation("en").unwrap();
    app.window().set_size(LogicalSize::new(1000.0, 600.0));
    app.set_loaded(true);
    app.global::<PlayerSidebarState>().set_sidebar(4);
    app.global::<PlayerCatalogState>()
        .set_playlist(ModelRc::new(VecModel::from(vec![CatalogRow {
            token: "clip-id".into(),
            label: "Fixture clip for editing".into(),
            ..Default::default()
        }])));
    crate::platform::text_edit::install_player_menu(&app);
    let copied = Rc::new(Cell::new(false));
    let seen = copied.clone();
    let weak = app.as_weak();
    app.global::<PlaylistInteraction>()
        .on_edit(move |operation, apply| {
            let current = weak.upgrade().unwrap();
            let focus = current
                .global::<PlaylistInteraction>()
                .get_focused_playlist_token();
            if operation != PlaylistEdit::Copy || focus != "clip-id" {
                return false;
            }
            if apply {
                seen.set(true);
            }
            true
        });

    app.show().unwrap();
    slint::platform::update_timers_and_animations();
    let row = ElementHandle::find_by_accessible_label(&app, "Fixture clip for editing")
        .find(|item| item.size().height > 0.0)
        .unwrap();
    let position = row.absolute_position();
    click(
        &app,
        LogicalPosition::new(position.x + 10.0, position.y + 8.0),
    );
    assert_eq!(
        app.global::<PlaylistInteraction>()
            .get_focused_playlist_token(),
        "clip-id"
    );

    open_edit_menu(&app);
    let popup = app.global::<PlaylistPluginPopupState>();
    let rows = popup.get_panels().row_data(0).unwrap().rows;
    assert!(
        rows.iter()
            .any(|item| item.title == "Undo" && !item.enabled)
    );
    choose_edit(&app, "Copy");
    assert!(copied.get());
    assert_eq!(
        app.global::<PlaylistInteraction>()
            .get_focused_playlist_token(),
        "clip-id"
    );
}
