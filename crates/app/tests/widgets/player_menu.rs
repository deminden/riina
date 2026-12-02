use riina_ui::{MenuShortcutRow, PlayerMenuCatalog};
use slint::{Keys, ModelRc, VecModel};

#[test]
fn playback_menu_displays_readable_shortcuts_and_separates_chapters()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let (app, menu) = PlayerMenuCatalog::new_player()?;
    slint::select_bundled_translation("en")?;
    app.set_snapshot_menu_shortcuts(true);
    let mut shortcuts = vec![MenuShortcutRow::default(); 11];
    shortcuts[0].shortcut = Keys::from_parts(["Space"])?;
    shortcuts[2].shortcut = Keys::from_parts(["RightArrow"])?;
    shortcuts[3].shortcut = Keys::from_parts(["LeftArrow"])?;
    shortcuts[6].shortcut = Keys::from_parts(["Control", "Shift", "F10"])?;
    shortcuts[7].shortcut = Keys::from_parts(["Control", "CloseBracket"])?;
    shortcuts[8].shortcut = Keys::from_parts(["Control", "Alt?", "OpenBracket"])?;
    app.set_menu_shortcuts(ModelRc::new(VecModel::from(shortcuts)));

    let playback = menu
        .items()
        .into_iter()
        .find(|item| item.title == "Playback")
        .ok_or("Missing Playback menu")?;
    for (title, shortcut) in [
        ("Resume", "Space"),
        ("Step Forward 5s", "→"),
        ("Step Backward 5s", "←"),
        ("Jump to…", "Ctrl+J"),
        ("Reset Speed", "Ctrl+Shift+F10"),
        ("Speed Up by 2x", "Ctrl+]"),
        ("Speed Down by 0.5x", "Ctrl+["),
    ] {
        let item = playback
            .children
            .iter()
            .find(|item| item.title == title)
            .ok_or_else(|| format!("Missing Playback item {title}"))?;
        assert_eq!(item.shortcut, shortcut, "{title}");
    }
    assert!(playback.children.windows(3).any(|items| {
        items[0].title == "Previous Media"
            && items[1].separator
            && items[2].title == "Show Chapters Panel"
    }));
    Ok(())
}
