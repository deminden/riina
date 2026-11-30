use i_slint_backend_testing::ElementHandle;
use riina_ui::{PlaybackHistoryAction, PlaybackHistoryRow, PlaybackHistoryWindow};
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize, ModelRc, SharedString, VecModel,
    platform::{Key, PointerEventButton, WindowEvent},
};
use std::{cell::RefCell, rc::Rc};

#[test]
fn history_context_menu_follows_rows_groups_and_open_space()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let history = PlaybackHistoryWindow::new()?;
    history.window().set_size(LogicalSize::new(800.0, 600.0));
    let rows = vec![
        PlaybackHistoryRow {
            is_group: true,
            group_key: "group".into(),
            label: "Recent activity".into(),
            ..PlaybackHistoryRow::default()
        },
        PlaybackHistoryRow {
            available: true,
            local_file: true,
            label: "History clip".into(),
            path: "/media/clip.mkv".into(),
            ..PlaybackHistoryRow::default()
        },
        PlaybackHistoryRow {
            available: true,
            local_folder: true,
            label: "Saved folder".into(),
            path: "/media/saved".into(),
            ..PlaybackHistoryRow::default()
        },
    ];
    history.set_rows(ModelRc::new(VecModel::from(rows)));
    let actions = Rc::new(RefCell::new(Vec::new()));
    let recorded = actions.clone();
    history.on_context_action(move |action, path| recorded.borrow_mut().push((action, path)));
    let toggles = Rc::new(RefCell::new(Vec::new()));
    let recorded = toggles.clone();
    history.on_toggle_group(move |group| recorded.borrow_mut().push(group));
    history.show()?;

    let outline = ElementHandle::find_by_element_type_name(&history, "HistoryOutline")
        .next()
        .ok_or("History outline missing")?;
    let row_center = |label: &str| {
        let row = ElementHandle::find_by_accessible_label(&history, label)
            .next()
            .ok_or("Accessible history row missing")?;
        let position = row.absolute_position();
        Ok::<_, Box<dyn std::error::Error>>(LogicalPosition::new(
            position.x + 200.0,
            position.y + row.size().height / 2.0,
        ))
    };
    let group = row_center("Recent activity")?;
    let media = row_center("History clip")?;
    let folder = row_center("Saved folder")?;
    let origin = outline.absolute_position();
    let blank = LogicalPosition::new(origin.x + 200.0, origin.y + outline.size().height / 2.0);

    click(&history, group, PointerEventButton::Left);
    assert_eq!(toggles.take(), [SharedString::from("group")]);

    let menu_items = || ElementHandle::find_by_element_id(&history, "MenuItemBase::label");
    let play = || menu_items().next().ok_or("Play menu item missing");
    let remove = || {
        menu_items()
            .collect::<Vec<_>>()
            .into_iter()
            .nth_back(1)
            .ok_or("Remove menu item missing")
    };
    // A menu still opens on the blank outline when nothing is selected.
    click(&history, blank, PointerEventButton::Right);
    remove()?.mock_single_click(PointerEventButton::Left);
    assert!(actions.borrow().is_empty());
    press(&history, Key::Escape);

    // The inner menu belongs to the clicked media row, even without selection.
    click(&history, media, PointerEventButton::Right);
    play()?.mock_single_click(PointerEventButton::Left);
    assert_eq!(
        actions.take(),
        [(
            PlaybackHistoryAction::Play,
            SharedString::from("/media/clip.mkv")
        )]
    );

    click(&history, folder, PointerEventButton::Right);
    menu_items()
        .last()
        .ok_or("Move to Trash menu item missing")?
        .mock_single_click(PointerEventButton::Left);
    assert!(actions.borrow().is_empty());
    press(&history, Key::Escape);
    click(&history, folder, PointerEventButton::Right);
    menu_items()
        .nth(2)
        .ok_or("Show in File Manager menu item missing")?
        .mock_single_click(PointerEventButton::Left);
    assert_eq!(
        actions.take(),
        [(PlaybackHistoryAction::Reveal, "/media/saved".into())]
    );
    click(&history, folder, PointerEventButton::Right);
    menu_items()
        .nth(1)
        .ok_or("Play in New Window menu item missing")?
        .mock_single_click(PointerEventButton::Left);
    assert_eq!(
        actions.take(),
        [(
            PlaybackHistoryAction::PlayInNewWindow,
            "/media/saved".into()
        )]
    );

    history.set_selected_menu_row(1);
    history.set_has_playable_selection(true);
    history.set_has_revealable_selection(true);
    history.set_has_trashable_selection(true);
    for position in [group, blank] {
        click(&history, position, PointerEventButton::Right);
        remove()?.mock_single_click(PointerEventButton::Left);
        assert_eq!(actions.take(), [(PlaybackHistoryAction::Remove, "".into())]);
    }
    assert!(toggles.borrow().is_empty());
    press(&history, Key::Menu);
    play()?.mock_single_click(PointerEventButton::Left);
    assert_eq!(actions.take(), [(PlaybackHistoryAction::Play, "".into())]);
    Ok(())
}

fn click(history: &PlaybackHistoryWindow, position: LogicalPosition, button: PointerEventButton) {
    history
        .window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    history
        .window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    history
        .window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    super::flush();
}

fn press(history: &PlaybackHistoryWindow, key: Key) {
    history
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    history
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
    super::flush();
}
