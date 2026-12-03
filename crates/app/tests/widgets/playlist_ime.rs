//! Playlist input ownership and candidate geometry on the widget backend.
use super::{workflows::*, *};

#[test]
fn playlist_ime_tracks_the_focused_row_and_releases_to_quick_settings() {
    let app = player(0);
    for leading in [false, true] {
        let sidebar = app.global::<PlayerSidebarState>();
        sidebar.set_sidebar(0);
        sidebar.set_leading_sidebar(0);
        flush();
        sidebar.set_playlist_at_leading(leading);
        sidebar.set_settings_at_leading(!leading);
        if leading {
            sidebar.set_leading_sidebar(4);
            sidebar.set_sidebar(1);
        } else {
            sidebar.set_leading_sidebar(1);
            sidebar.set_sidebar(4);
        }
        app.window().set_size(LogicalSize::new(1100.0, 620.0));
        let preferences = app.global::<PlayerPreferences>();
        preferences.set_playlist_show_metadata_in_music_mode(false);
        preferences.set_playlist_show_metadata(false);
        app.global::<PlayerCatalogState>()
            .set_playlist(playlist_model(12));
        flush();

        let target_updates = Rc::new(RefCell::new(Vec::new()));
        let observed = target_updates.clone();
        let interaction = app.global::<PlaylistInteraction>();
        let input = app.global::<CatalogTypeSelect>();
        input.on_input_method(move |target| observed.borrow_mut().push(target));
        let row = || playlist_row(&app, "Clip 1");
        focus(&app, &row());
        let original = input.get_target();
        assert_eq!(original.owner, CatalogInputOwner::Playlist);
        assert_eq!(interaction.get_focused_playlist_token(), "2");
        assert_eq!(
            interaction.get_focused_playlist_viewport(),
            if leading {
                PlaylistViewport::Leading
            } else {
                PlaylistViewport::Trailing
            }
        );

        target_updates.borrow_mut().clear();
        app.window().set_size(LogicalSize::new(940.0, 540.0));
        preferences.set_playlist_show_metadata(true);
        flush();
        // The headless backend evaluates the resized scroll layout on access.
        let resized_row = row();
        let resized_position = resized_row.absolute_position();
        let resized_height = resized_row.size().height;
        flush();
        let moved = input.get_target();
        assert_eq!(moved.owner, CatalogInputOwner::Playlist);
        assert!(
            moved.height > original.height,
            "Ime target {original:?} to {moved:?}, resized row height {resized_height}"
        );
        if !leading {
            assert!(moved.x < original.x);
        }
        assert!((moved.y - resized_position.y).abs() < 0.1);
        assert!(
            target_updates
                .borrow()
                .iter()
                .all(|target| target.owner == CatalogInputOwner::Playlist)
        );
        assert_eq!(target_updates.borrow().last(), Some(&moved));

        app.window()
            .dispatch_event(WindowEvent::WindowActiveChanged(false));
        flush();
        assert_eq!(interaction.get_focused_playlist_token(), "2");
        assert_eq!(input.get_target().owner, CatalogInputOwner::None);
        app.window()
            .dispatch_event(WindowEvent::WindowActiveChanged(true));
        flush();
        assert_eq!(input.get_target().owner, CatalogInputOwner::Playlist);

        focus(&app, &field(&app, "Audio delay in seconds"));
        assert_eq!(input.get_target().owner, CatalogInputOwner::None);
        assert!(interaction.get_focused_playlist_token().is_empty());
        assert!(
            target_updates
                .borrow()
                .last()
                .is_some_and(|target| target.owner == CatalogInputOwner::None)
        );
        assert!(
            app.global::<PlayerSidebarState>()
                .get_quick_settings_input_focused()
        );
    }
}
