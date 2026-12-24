//! Screen readers need a name for every control that takes input.
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery, ElementRoot};
use slint::ComponentHandle;
use std::collections::BTreeSet;

fn takes_input(role: AccessibleRole) -> bool {
    matches!(
        role,
        AccessibleRole::Button
            | AccessibleRole::Checkbox
            | AccessibleRole::Combobox
            | AccessibleRole::RadioButton
            | AccessibleRole::Slider
            | AccessibleRole::Spinbox
            | AccessibleRole::Switch
            | AccessibleRole::Tab
            | AccessibleRole::TextInput
    )
}

fn unnamed(window: &impl ElementRoot) -> BTreeSet<String> {
    slint::platform::update_timers_and_animations();
    ElementQuery::from_root(window)
        .match_descendants()
        .match_predicate(|element: &ElementHandle| {
            element.accessible_role().is_some_and(takes_input)
                && element.accessible_label().unwrap_or_default().is_empty()
        })
        .find_all()
        .iter()
        .map(|element| {
            format!(
                "{:?} {:?} {:?} {:?} {:?}",
                element.accessible_role(),
                element.id(),
                element.type_name(),
                element.absolute_position(),
                element.size()
            )
        })
        .collect()
}

macro_rules! check {
    ($found:ident, $($window:ident),+ $(,)?) => {
        $(
            let window = riina_ui::$window::new().unwrap();
            window.show().unwrap();
            $found.push((stringify!($window).to_owned(), unnamed(&window)));
            window.hide().unwrap();
        )+
    };
}

#[test]
fn every_control_has_a_name() {
    i_slint_backend_testing::init_no_event_loop();
    let mut found = Vec::new();
    let settings = crate::PreferencesWindow::new().unwrap();
    // Tall enough to show every page without scrolling.
    settings
        .window()
        .set_size(slint::LogicalSize::new(900.0, 4000.0));
    settings.show().unwrap();
    let general = settings.general_settings();
    general.set_when_media_opened_expanded(true);
    general.set_pause_resume_when_expanded(true);
    settings.audio_settings().set_audio_spdif_expanded(true);
    let subtitles = settings.subtitle_settings();
    subtitles.set_subtitle_auto_load_advanced_expanded(true);
    subtitles.set_subtitle_text_advanced_expanded(true);
    settings.set_liquid_glass_expanded(true);
    settings.set_osd_suppression_expanded(true);
    let sizing = settings.global::<riina_ui::WindowSizingSettings>();
    sizing.set_initial_window_size_enabled(true);
    sizing.set_initial_window_position_enabled(true);
    for pane in 0..11 {
        settings.set_selected_pane(pane);
        found.push((format!("Settings page {pane}"), unnamed(&settings)));
    }
    let player = crate::PlayerWindow::new().unwrap();
    player.set_loaded(true);
    player
        .window()
        .set_size(slint::LogicalSize::new(1600.0, 3000.0));
    player.show().unwrap();
    for pane in 0..8 {
        player.sidebar_state().set_sidebar(pane);
        found.push((format!("Player sidebar {pane}"), unnamed(&player)));
    }
    player.sidebar_state().set_sidebar(0);
    let dialogs = player.dialog_state();
    dialogs.set_dialog_open(true);
    dialogs.set_jump_time_dialog_visible(true);
    found.push(("Jump dialog".into(), unnamed(&player)));
    dialogs.set_jump_time_dialog_visible(false);
    dialogs.set_url_dialog_visible(true);
    found.push(("URL dialog".into(), unnamed(&player)));
    dialogs.set_url_dialog_visible(false);
    dialogs.set_dialog_open(false);
    player.music_mode_state().set_music_mode(true);
    found.push(("Music Mode".into(), unnamed(&player)));
    check!(
        found,
        OpenUrlWindow,
        ReleaseHighlightsWindow,
        WelcomeWindow,
        FontPicker,
        PlaybackHistoryWindow,
        PluginDeveloperTool,
        VideoFilterDecoderWindow,
        OnlineSubtitlesWindow,
        PluginInteractionWindow,
        UpdateWindow,
        MediaInspectorWindow,
        VideoFiltersWindow,
        LogViewerWindow,
        AboutWindow,
        MediaOpenErrorWindow,
    );
    found.retain(|(_, controls)| !controls.is_empty());
    assert!(found.is_empty(), "Controls without a name: {found:#?}");
}
