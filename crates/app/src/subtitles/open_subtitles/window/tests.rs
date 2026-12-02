use super::*;
use std::time::Duration;

#[test]
fn a_single_builtin_match_downloads_and_only_multiple_matches_open_the_chooser()
-> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let player = PlayerWindow::new()?;
    let window = OnlineSubtitlesWindow::new()?;
    let search = SearchState::default();
    install_selection(&window, &search);
    let requested = Rc::new(Cell::new(None));
    let observed = requested.clone();
    let selected = search.clone();
    window.on_download_selected(move || {
        let rows = riina_core::sync::lock(&selected.rows);
        let indices = selected.selection.borrow().indices();
        observed.set(indices.first().map(|index| rows[*index].file_id));
    });
    let row = |file_id| ResultRow {
        provider: ChoiceProvider::Assrt,
        file_id,
        file_name: "Episode.srt".into(),
        language: "English".into(),
        release: "Episode".into(),
        year: None,
        downloads: None,
        rating: None,
        uploaded_at: None,
    };

    present_results(&player, &window, &search.rows, Provider::Assrt, vec![]);
    assert!(!window.window().is_visible());
    assert_eq!(requested.get(), None);
    assert_eq!(window.get_selected_count(), 0);
    assert!(window.get_status_text().contains("No matching subtitles"));
    assert_eq!(player.get_status(), window.get_status_text());
    present_results(
        &player,
        &window,
        &search.rows,
        Provider::Assrt,
        vec![row(12)],
    );
    assert_eq!(requested.get(), Some(12));
    assert_eq!(window.get_selected_count(), 1);
    assert!(!window.window().is_visible());
    requested.set(None);
    present_results(
        &player,
        &window,
        &search.rows,
        Provider::Assrt,
        vec![row(10), row(11)],
    );
    assert!(window.window().is_visible());
    assert_eq!(requested.get(), None);
    assert_eq!(window.get_selected_count(), 0);
    window.hide()?;
    Ok(())
}

#[test]
fn plugin_result_chooser_passes_row_selection_to_download() -> Result<(), slint::PlatformError> {
    use slint::platform::{PointerEventButton, WindowEvent};
    i_slint_backend_testing::init_no_event_loop();
    let window = OnlineSubtitlesWindow::new()?;
    window
        .window()
        .set_size(slint::LogicalSize::new(620.0, 430.0));
    window.set_provider_index(3);
    window.set_results(ModelRc::new(VecModel::from(vec![
        crate::OnlineSubtitleRow {
            file_name: "First subtitle".into(),
            ..Default::default()
        },
        crate::OnlineSubtitleRow {
            file_name: "Second subtitle".into(),
            ..Default::default()
        },
    ])));
    window.show()?;
    let selected = Rc::new(Cell::new(None));
    let downloads = Rc::new(Cell::new(None));
    let chosen = selected.clone();
    let owner = window.as_weak();
    window.on_select_result(move |index, _, _| {
        chosen.set(Some(index));
        if let Some(window) = owner.upgrade() {
            window.set_selected_count(1);
        }
    });
    let finished = downloads.clone();
    window.on_download_selected(move || finished.set(selected.get()));
    let click = |x, y| {
        let position = slint::LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        window
            .window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        window
            .window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        window
            .window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    };
    click(68.0, 137.0);
    assert_eq!(window.get_selected_count(), 1);
    click(555.0, 400.0);
    assert_eq!(downloads.get(), Some(0));
    let cancelled = Rc::new(Cell::new(false));
    let cancel = cancelled.clone();
    window.on_cancel(move || cancel.set(true));
    window.set_downloading(true);
    click(452.0, 400.0);
    assert!(cancelled.get());
    window.hide()?;
    Ok(())
}

#[test]
fn subtitle_results_keep_keyboard_selection_visible_and_block_repeat_downloads()
-> Result<(), slint::PlatformError> {
    use i_slint_backend_testing::ElementHandle;
    use slint::platform::{Key, WindowEvent};

    i_slint_backend_testing::init_no_event_loop();
    let window = OnlineSubtitlesWindow::new()?;
    window
        .window()
        .set_size(slint::LogicalSize::new(620.0, 320.0));
    let search = SearchState::default();
    install_selection(&window, &search);
    show_results(
        &window,
        &search.rows,
        Provider::OpenSubtitles,
        (1..=16)
            .map(|file_id| ResultRow {
                provider: ChoiceProvider::OpenSubtitles,
                file_id,
                file_name: format!("Fixture {file_id:02}.srt"),
                language: "English".into(),
                release: String::new(),
                year: None,
                downloads: None,
                rating: None,
                uploaded_at: None,
            })
            .collect(),
    );
    window.show()?;
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    let row = |index: i32| {
        ElementHandle::find_by_accessible_label(
            &window,
            &format!("Fixture {index:02}.srt, English"),
        )
        .next()
        .unwrap()
    };
    let release = |key: Key| {
        window
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(32));
    };
    let down = |key: Key| {
        window
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    };
    let press = |key| {
        down(key);
        release(key);
    };
    let selection = || search.selection.borrow().indices();

    row(1).invoke_accessible_default_action();
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(32));
    assert_eq!(selection(), [0]);
    press(Key::End);
    assert_eq!(selection(), [15]);
    assert_eq!(row(16).accessible_item_selected(), Some(true));
    let bottom = row(16).absolute_position().y + row(16).size().height;
    assert!(bottom <= 264.0, "last subtitle row ends at {bottom}");

    down(Key::Control);
    press(Key::Home);
    assert_eq!(selection(), [15]);
    press(Key::Space);
    release(Key::Control);
    assert_eq!(selection(), [0, 15]);
    down(Key::Shift);
    press(Key::End);
    release(Key::Shift);
    assert_eq!(selection(), (0..16).collect::<Vec<_>>());

    let downloads = Rc::new(Cell::new(0));
    let calls = downloads.clone();
    let owner = window.as_weak();
    window.on_download_selected(move || {
        calls.set(calls.get() + 1);
        owner.upgrade().unwrap().set_downloading(true);
    });
    let cancelled = Rc::new(Cell::new(false));
    let cancel = cancelled.clone();
    window.on_cancel(move || cancel.set(true));
    press(Key::Return);
    assert!(window.get_downloading());
    press(Key::Return);
    assert_eq!(downloads.get(), 1);
    assert!(!cancelled.get());
    press(Key::Escape);
    assert!(cancelled.get());
    window.hide()?;
    Ok(())
}

#[test]
fn subtitle_chooser_localizes_counts_and_keeps_actions_in_the_minimum_width()
-> Result<(), slint::PlatformError> {
    use i_slint_backend_testing::ElementHandle;

    i_slint_backend_testing::init_no_event_loop();
    let window = OnlineSubtitlesWindow::new()?;
    window.set_provider_index(1);
    window.set_selected_count(2);
    window
        .window()
        .set_size(slint::LogicalSize::new(620.0, 320.0));
    window.show()?;
    let provider_actions = Rc::new(Cell::new(0));
    let calls = provider_actions.clone();
    window.on_open_assrt_site(move || calls.set(calls.get() + 1));
    let element = |label| {
        ElementHandle::find_by_accessible_label(&window, label)
            .next()
            .unwrap_or_else(|| panic!("missing subtitle control {label:?}"))
    };
    let edge = |element: &ElementHandle| element.absolute_position().x + element.size().width;

    for (locale, title, download, cancel, link, two, five) in [
        (
            "en",
            "Subtitle search title",
            "Download Selected",
            "Cancel",
            "Subtitles provided by Assrt.net",
            "2 subtitles selected.",
            "5 subtitle matches found on Assrt.net.",
        ),
        (
            "ru",
            "Название для поиска субтитров",
            "Скачать выбранные",
            "Отмена",
            "Субтитры предоставлены Assrt.net",
            "Выбрано 2 файла субтитров.",
            "В Assrt.net найдено 5 совпадений.",
        ),
        (
            "ar",
            "عنوان البحث عن الترجمة",
            "تنزيل المحدد",
            "إلغاء",
            "الترجمات مقدّمة من Assrt.net",
            "حُدّدت ترجمتان.",
            "عُثر على 5 ترجمات مطابقة في Assrt.net.",
        ),
    ] {
        slint::select_bundled_translation(locale).map_err(|error| error.to_string())?;
        i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
        assert_eq!(window.invoke_selection_message(2), two);
        assert_eq!(window.invoke_results_message("Assrt.net".into(), 5), five);
        assert!(element(title).size().width > 0.0);
        let provider = element(link);
        let cancellation = element(cancel);
        let download = element(download);
        assert!(edge(&provider) <= cancellation.absolute_position().x);
        assert!(edge(&cancellation) <= download.absolute_position().x);
        assert!(edge(&download) <= 620.0);
        provider.invoke_accessible_default_action();
    }

    assert_eq!(provider_actions.get(), 3);
    window.hide()?;
    slint::select_bundled_translation("en").map_err(|error| error.to_string())?;
    Ok(())
}

#[test]
fn automatic_search_timer_tracks_the_live_setting() -> Result<(), slint::PlatformError> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let playback = Arc::new(Mutex::new(Arc::new(riina_core::Playback::default())));
    let readiness = Arc::new(Readiness::default());
    let requested = Rc::new(SearchRequests::default());
    let timer = install_automatic_search(&app, playback, readiness, requested.clone());
    assert!(!timer.running());

    app.global::<riina_ui::PlayerPreferences>()
        .set_open_subtitles_auto_search(true);
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    assert!(!timer.running());
    app.set_loaded(true);
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    assert!(timer.running());
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(500));
    assert!(requested.automatic.get().is_none());

    app.global::<riina_ui::PlayerPreferences>()
        .set_open_subtitles_auto_search(false);
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    assert!(!timer.running());

    app.global::<riina_ui::PlayerPreferences>()
        .set_open_subtitles_auto_search(true);
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    assert!(timer.running());
    app.set_loaded(false);
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    assert!(!timer.running());
    drop(timer);
    app.global::<riina_ui::PlayerPreferences>()
        .set_open_subtitles_auto_search(false);
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    Ok(())
}
