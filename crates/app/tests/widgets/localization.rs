use i_slint_backend_testing::ElementHandle;
use riina_ui::{
    AboutWindow, LogViewerWindow, OpenUrlWindow, PlaybackHistoryConfirmation,
    PlaybackHistoryConfirmationKind as HistoryAction, PlaybackHistoryWindow, PreferencesWindow,
    RecentMediaRow, UtilitySettingsState, VideoFiltersWindow, WelcomeWindow,
};
use slint::{ComponentHandle, LogicalSize, ModelRc, VecModel, select_bundled_translation};
use std::{cell::Cell, rc::Rc};

#[test]
fn history_confirmations_use_the_active_language_and_preserve_file_names()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let history = PlaybackHistoryWindow::new()?;
    let filename = "2026 — حلقة #2.avi";
    for (language, removal, trash) in [
        (
            "en",
            "Remove 2 items from the playback history?",
            "Move to Trash",
        ),
        (
            "ru",
            "Удалить 2 записи из истории воспроизведения?",
            "Переместить в корзину",
        ),
        (
            "ar",
            "هل تريد إزالة عنصرين من سجل التشغيل؟",
            "نقل إلى سلة المهملات",
        ),
    ] {
        select_bundled_translation(language)?;
        history.set_pending_confirmation(PlaybackHistoryConfirmation {
            kind: HistoryAction::Remove,
            count: 2,
            ..Default::default()
        });
        assert_eq!(history.get_confirmation_description(), removal);

        history.set_pending_confirmation(PlaybackHistoryConfirmation {
            kind: HistoryAction::Trash,
            count: 1,
            filename: filename.into(),
        });
        assert_eq!(history.get_confirmation_button(), trash);
        for use_recycle_bin in [false, true] {
            history.set_use_recycle_bin(use_recycle_bin);
            assert!(
                history
                    .get_confirmation_description()
                    .contains(&format!("\u{2068}{filename}\u{2069}"))
            );
        }
    }
    select_bundled_translation("en")?;
    assert_eq!(
        history.get_confirmation_description(),
        format!("Move \u{2068}{filename}\u{2069} to the Recycle Bin?")
    );
    Ok(())
}

#[test]
fn default_application_feedback_localizes_counts_and_keeps_system_details()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let window = PreferencesWindow::new()?;
    let feedback = window.global::<UtilitySettingsState>();
    let detail = "/tmp/音声 & video.mkv: EACCES";
    for (language, updating, error_prefix) in [
        ("en", "Updating file associations…", "Could not register"),
        (
            "ru",
            "Обновление сопоставлений файлов…",
            "Не удалось зарегистрировать",
        ),
        ("ar", "جارٍ تحديث اقترانات الملفات…", "تعذر تسجيل"),
    ] {
        select_bundled_translation(language)?;
        assert_eq!(feedback.get_default_app_updating(), updating);
        let error = feedback.invoke_default_app_registration_failed(detail.into());
        assert!(error.starts_with(error_prefix));
        assert!(error.contains(&format!("\u{2068}{detail}\u{2069}")));
        for count in [1, 2, 5, 17] {
            let replies = [
                feedback.invoke_default_app_windows_ready(count),
                feedback.invoke_default_app_macos_ready(count),
                feedback.invoke_default_app_linux_ready(count),
            ];
            for reply in replies {
                assert!(reply.contains(&count.to_string()));
                assert!(!reply.contains("{n}"));
            }
        }
    }
    select_bundled_translation("en")?;
    Ok(())
}

#[test]
fn bundled_languages_render_labels_and_preserve_actions_in_narrow_dialogs()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let welcome = WelcomeWindow::new()?;
    welcome.set_recent_media(ModelRc::new(VecModel::from(vec![RecentMediaRow {
        token: "localized.mkv".into(),
        title: "مقطع اختبار".into(),
        position_label: "01:23".into(),
    }])));
    let activated = Rc::new(Cell::new(0));
    let recorded = activated.clone();
    welcome.on_open_file(move || recorded.set(recorded.get() + 1));
    welcome.show()?;

    let stream = OpenUrlWindow::new()?;
    stream.set_authentication_available(true);
    stream.window().set_size(LogicalSize::new(380., 250.));
    stream.show()?;
    let history = PlaybackHistoryWindow::new()?;
    history.window().set_size(LogicalSize::new(400., 200.));
    history.show()?;
    let filters = VideoFiltersWindow::new()?;
    let about = AboutWindow::new()?;
    let log = LogViewerWindow::new()?;
    log.set_logs_available(true);
    log.set_visible_entry_count(4);
    log.set_total_entry_count(10);

    select_bundled_translation("en")?;
    assert_eq!(
        stream.get_invalid_address_message(),
        "Enter a valid stream URL"
    );
    assert_eq!(filters.get_preset_prompt(), "Choose Preset…");
    log.set_selected_subsystem_count(1);
    assert_eq!(log.get_selected_subsystems_label(), "1 Subsystem");
    assert_eq!(
        log.get_status_text(),
        "1 Subsystem · All Levels · 4 of 10 log entries"
    );

    select_bundled_translation("ru")?;
    super::flush();
    let file = ElementHandle::find_by_accessible_label(&welcome, "Открыть медиафайл")
        .next()
        .ok_or("Missing Russian file action")?;
    file.mock_single_click(slint::platform::PointerEventButton::Left);
    assert_eq!(activated.get(), 1);
    assert_eq!(about.get_engine_label(), "Проверяется версия libmpv…");
    let history_search_options =
        ElementHandle::find_by_accessible_label(&history, "Параметры поиска в истории")
            .next()
            .ok_or("Missing Russian History search options")?;
    assert!(
        history_search_options.absolute_position().x + history_search_options.size().width <= 400.
    );
    history.hide()?;
    let caption = "Запомнить имя пользователя и пароль для этого сервера";
    assert!(
        ElementHandle::find_by_accessible_label(&stream, caption)
            .next()
            .is_some()
    );
    let remember = ElementHandle::find_by_element_id(&stream, "OpenUrlWindow::remember-caption")
        .next()
        .ok_or("Missing Russian authentication action")?;
    let position = remember.absolute_position();
    let size = remember.size();
    assert!(size.width > 0. && size.height > 0.);
    assert!(position.x >= 0. && position.x + size.width <= 380.);
    assert!(position.y >= 0. && position.y + size.height <= 250.);
    remember.mock_single_click(slint::platform::PointerEventButton::Left);
    assert!(stream.get_remember());
    for (count, expected) in [
        (2, "2 подсистемы"),
        (5, "5 подсистем"),
        (21, "21 подсистема"),
    ] {
        log.set_selected_subsystem_count(count);
        assert_eq!(log.get_selected_subsystems_label(), expected);
    }

    select_bundled_translation("ar")?;
    super::flush();
    assert_eq!(stream.get_invalid_address_message(), "أدخل رابط بث صالحًا");
    log.set_selected_subsystem_count(2);
    assert_eq!(log.get_selected_subsystems_label(), "نظامان فرعيان");
    assert_eq!(
        log.get_status_text(),
        "نظامان فرعيان · جميع المستويات · إدخالات السجل: 4 من 10"
    );
    assert!(
        ElementHandle::find_by_accessible_label(&welcome, "استئناف مقطع اختبار، 01:23")
            .next()
            .is_some()
    );

    select_bundled_translation("en")?;
    exercise_welcome_documents()?;
    stream.hide()?;
    welcome.hide()?;
    Ok(())
}

fn exercise_welcome_documents() -> Result<(), Box<dyn std::error::Error>> {
    use slint::platform::{Key, PointerEventButton, WindowEvent};
    use std::cell::RefCell;

    let welcome = WelcomeWindow::new()?;
    let rows = (1..=10)
        .map(|index| RecentMediaRow {
            token: format!("directory/recording {index}.mkv").into(),
            title: format!("Recording {index}").into(),
            ..RecentMediaRow::default()
        })
        .collect::<Vec<_>>();
    welcome.set_recent_documents(ModelRc::new(VecModel::from(rows.clone())));
    welcome.set_selection_index(0);
    let received = Rc::new(RefCell::new(Vec::new()));
    let events = received.clone();
    welcome.on_open_recent(move |token, resume| events.borrow_mut().push((token, resume)));
    welcome.show()?;
    super::flush();
    let press = |key: Key| {
        let text: slint::SharedString = key.into();
        welcome
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        welcome
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    };
    for _ in 1..rows.len() {
        press(Key::DownArrow);
    }
    press(Key::Return);
    super::flush();
    let last = ElementHandle::find_by_accessible_label(&welcome, "Recording 10")
        .next()
        .ok_or("Welcome hid recent documents without a Resume entry")?;
    assert!(last.absolute_position().y + last.size().height <= 440.0);
    for _ in 1..rows.len() {
        press(Key::UpArrow);
    }
    super::flush();
    let first = ElementHandle::find_by_accessible_label(&welcome, "Recording 1")
        .next()
        .ok_or("Missing first recording")?;
    first.mock_single_click(PointerEventButton::Left);
    assert_eq!(
        *received.borrow(),
        [
            (rows[9].token.clone(), false),
            (rows[0].token.clone(), false)
        ]
    );
    welcome.hide()?;
    Ok(())
}

#[test]
fn quick_settings_translate_controls_and_keep_playback_values()
-> Result<(), Box<dyn std::error::Error>> {
    use riina_ui::{
        CatalogRow, CatalogSelection, PlaybackSubtitleState, PlaybackVideoState, PlayerMenuActions,
        PlayerSidebarActions,
    };
    use std::cell::RefCell;

    let app = super::player(5);
    app.window().set_size(LogicalSize::new(335., 880.));
    super::connect_settings_tabs(&app);
    let actions = app.global::<PlayerSidebarActions>();
    let aspect = Rc::new(RefCell::new(None));
    let recorded = aspect.clone();
    actions.on_set_video_aspect(move |value| {
        recorded.replace(Some(value));
    });
    let track = Rc::new(RefCell::new(None));
    let recorded = track.clone();
    app.global::<PlayerMenuActions>()
        .on_select_item(move |kind, token| {
            recorded.replace(Some((kind, token)));
        });
    let video = app.global::<PlaybackVideoState>();
    video.set_video_aspect_known(true);
    video.set_video_aspect_presets(ModelRc::new(VecModel::from(
        riina_core::video_controls::ASPECT_PRESETS
            .map(slint::SharedString::from)
            .to_vec(),
    )));
    let subtitles = app.global::<PlaybackSubtitleState>();
    subtitles.set_secondary_subtitle_tracks(ModelRc::new(VecModel::from(vec![
        CatalogRow {
            token: "no".into(),
            label: "<None>".into(),
            ..CatalogRow::default()
        },
        CatalogRow {
            token: "42".into(),
            label: "映画 — 04".into(),
            ..CatalogRow::default()
        },
    ])));

    select_bundled_translation("ru")?;
    super::flush();
    let compact = ElementHandle::find_by_accessible_label(&app, "Компактный интерфейс")
        .find(|item| {
            item.accessible_role() == Some(i_slint_backend_testing::AccessibleRole::Checkbox)
        })
        .ok_or("Missing Russian compact interface toggle")?;
    assert!(compact.size().width > 0.);
    super::tab(&app, "Видео").invoke_accessible_default_action();
    super::flush();
    let default_aspect = super::field(&app, "Пропорции кадра: По умолчанию");
    assert!(default_aspect.size().width > 68.);
    default_aspect.invoke_accessible_default_action();
    assert_eq!(aspect.borrow().as_deref(), Some("Default"));
    assert!(
        super::field(&app, "Произвольная скорость воспроизведения")
            .size()
            .width
            > 0.
    );

    select_bundled_translation("ar")?;
    super::flush();
    super::tab(&app, "الترجمة").invoke_accessible_default_action();
    super::flush();
    let none = super::field(&app, "الترجمة الثانوية: <بلا مسار>");
    assert!(none.size().width > 0.);
    super::field(&app, "الترجمة الثانوية: 映画 — 04").invoke_accessible_default_action();
    let track = track.borrow();
    assert_eq!(
        track.as_ref().map(|(kind, token)| (*kind, token.as_str())),
        Some((CatalogSelection::SecondarySubtitle, "42"))
    );

    super::tab(&app, "الصوت").invoke_accessible_default_action();
    super::flush();
    assert!(super::field(&app, "ملف موازن الصوت: يدوي").size().width > 0.);
    select_bundled_translation("en")?;
    super::flush();
    assert!(super::field(&app, "Equalizer profile: Manual").size().width > 0.);
    app.hide()?;
    Ok(())
}

#[test]
fn player_controls_translate_current_actions_in_both_modes()
-> Result<(), Box<dyn std::error::Error>> {
    use riina_ui::{
        PlaybackAudioState, PlaybackTimelineState, PlayerControlsState, PlayerMenuActions,
        PlayerMusicModeState,
    };

    let app = super::player(0);
    let audio = app.global::<PlaybackAudioState>();
    let timeline = app.global::<PlaybackTimelineState>();
    audio.set_has_active_audio_track(true);
    timeline.set_duration(100.0);
    timeline.set_seekable(true);
    app.set_paused(true);
    app.global::<PlayerControlsState>()
        .set_controls_visible(true);
    let mute_calls = Rc::new(Cell::new(0));
    let observed = mute_calls.clone();
    app.global::<PlayerMenuActions>()
        .on_toggle_mute(move || observed.set(observed.get() + 1));

    select_bundled_translation("ru")?;
    super::flush();
    assert!(super::field(&app, "Позиция воспроизведения").size().width > 0.0);
    assert!(super::field(&app, "Воспроизвести").size().width > 0.0);
    super::field(&app, "Отключить звук").invoke_accessible_default_action();
    assert_eq!(mute_calls.get(), 1);

    audio.set_muted(true);
    select_bundled_translation("ar")?;
    super::flush();
    assert!(super::field(&app, "موضع التشغيل").size().width > 0.0);
    super::field(&app, "إلغاء كتم الصوت").invoke_accessible_default_action();
    assert_eq!(mute_calls.get(), 2);

    app.global::<PlayerMusicModeState>().set_music_mode(true);
    super::flush();
    assert!(super::field(&app, "الوسائط السابقة").size().width > 0.0);
    assert!(super::field(&app, "الوسائط التالية").size().width > 0.0);
    assert!(super::field(&app, "تشغيل").size().width > 0.0);
    select_bundled_translation("en")?;
    app.hide()?;
    Ok(())
}
