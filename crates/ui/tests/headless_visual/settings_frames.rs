use super::Baselines;
use riina_ui::{PreferencesSearchResult, PreferencesWindow, layout_settings_search_results};
use slint::{ComponentHandle, Image, PhysicalSize, PlatformError};
use std::error::Error;

fn light_settings(page: i32) -> Result<PreferencesWindow, PlatformError> {
    let window = PreferencesWindow::new()?;
    window.invoke_set_desktop_dark(false);
    window.set_disable_animations(true);
    window.set_selected_pane(page);
    Ok(window)
}

pub(super) fn pages(baselines: &mut Baselines) -> Result<(), Box<dyn Error>> {
    // Use the light reference appearance for these saved fixture comparisons.
    let pages = [
        "general",
        "interface",
        "video",
        "audio",
        "subtitles",
        "network",
        "control",
        "keys",
        "advanced",
        "plugins",
        "utilities",
    ];
    for (index, name) in pages.into_iter().enumerate() {
        let window = light_settings(index as i32)?;
        if name == "video" {
            window.set_live_text_available(true);
            window
                .global::<riina_ui::VideoSettingsState>()
                .set_tone_mapping_algorithm_options(
                    window
                        .global::<riina_ui::MediaSettingsText>()
                        .get_tone_mapping_algorithms(),
                );
        }
        if name == "audio" {
            let audio = window.global::<riina_ui::AudioSettingsState>();
            let media = window.global::<riina_ui::MediaSettingsText>();
            audio.set_audio_replay_gain_options(media.get_replay_gain_options());
            audio.set_audio_gapless_options(media.get_gapless_options());
            audio.set_audio_driver_options(slint::ModelRc::new(slint::VecModel::from(vec![
                "System Default".into(),
                "WASAPI".into(),
            ])));
            audio.set_audio_device_options(slint::ModelRc::new(slint::VecModel::from(vec![
                "[Autoselect device] auto".into(),
            ])));
        }
        window.show()?;
        baselines.verify(
            &format!("settings-{name}"),
            window.window(),
            PhysicalSize::new(750, 670),
        )?;
        if name == "video" {
            window.invoke_reveal_video_section(2);
            baselines.verify(
                "settings-video-color",
                window.window(),
                PhysicalSize::new(600, 480),
            )?;
        }
        if name == "network" {
            window.invoke_reveal_network_section(1);
            baselines.verify(
                "settings-network-connection",
                window.window(),
                PhysicalSize::new(600, 480),
            )?;
            window.invoke_reveal_network_section(0);
            baselines.verify(
                "settings-network-cache",
                window.window(),
                PhysicalSize::new(600, 480),
            )?;
            window.invoke_reveal_network_section(2);
            baselines.verify(
                "settings-network-online-videos",
                window.window(),
                PhysicalSize::new(600, 480),
            )?;
        }
        if name == "control" {
            window.window().set_size(PhysicalSize::new(600, 480));
            slint::platform::update_timers_and_animations();
            window.invoke_reveal_control_section(3);
            baselines.verify(
                "settings-control-seek",
                window.window(),
                PhysicalSize::new(600, 480),
            )?;
        }
        if name == "audio" {
            let audio = window.global::<riina_ui::AudioSettingsState>();
            audio.set_audio_spdif_expanded(true);
            baselines.verify(
                "settings-audio-passthrough",
                window.window(),
                PhysicalSize::new(750, 670),
            )?;
            audio.set_audio_spdif_expanded(false);
            window.invoke_reveal_audio_section(1);
            baselines.verify(
                "settings-audio-volume",
                window.window(),
                PhysicalSize::new(750, 670),
            )?;
            window.invoke_reveal_audio_section(2);
            baselines.verify(
                "settings-audio-other",
                window.window(),
                PhysicalSize::new(600, 480),
            )?;
        }
        if name == "subtitles" {
            window
                .global::<riina_ui::SubtitleSettingsState>()
                .set_subtitle_text_advanced_expanded(true);
            window.invoke_reveal_subtitle_section(2);
            baselines.verify(
                "settings-subtitles-style",
                window.window(),
                PhysicalSize::new(750, 670),
            )?;
        }
        window.hide()?;
    }
    Ok(())
}

pub(super) fn overlays(baselines: &mut Baselines) -> Result<(), Box<dyn Error>> {
    type OverlaySetup = fn(&PreferencesWindow);
    let cases: [(&str, i32, OverlaySetup); 6] = [
        ("settings-search-popup", 0, |window| {
            window.set_search_query("replaygain".into());
            let mut rows = vec![
                PreferencesSearchResult {
                    page_index: 3,
                    page_name: "Audio".into(),
                    is_header: true,
                    icon: Image::load_from_svg_data(include_bytes!(
                        "../../../../assets/icons/audio-page.svg"
                    ))
                    .unwrap_or_default(),
                    ..Default::default()
                },
                PreferencesSearchResult {
                    page_index: 3,
                    page_name: "Audio".into(),
                    section_name: "Volume".into(),
                    title: "ReplayGain".into(),
                    ..Default::default()
                },
                PreferencesSearchResult {
                    page_index: 3,
                    page_name: "Audio".into(),
                    section_name: "Volume".into(),
                    parent_name: "ReplayGain".into(),
                    title: "ReplayGain preamp (dB)".into(),
                    ..Default::default()
                },
            ];
            layout_settings_search_results(&mut rows);
            window.set_search_results(slint::ModelRc::new(slint::VecModel::from(rows)));
        }),
        ("settings-key-mapping-dialog", 7, |window| {
            let bindings = window.global::<riina_ui::KeyBindingSettingsState>();
            bindings.set_key_binding_editor_key("Ctrl+P".into());
            bindings.set_key_binding_editor_action("cycle pause".into());
            bindings.set_key_binding_editor_open(true);
        }),
        ("settings-key-profile-create-dialog", 7, |window| {
            window
                .global::<riina_ui::KeyBindingSettingsState>()
                .set_key_binding_profile_editor_name("Viewing".into());
            window
                .global::<riina_ui::KeyBindingSettingsState>()
                .set_key_binding_profile_editor_open(true);
        }),
        ("settings-key-profile-delete-dialog", 7, |window| {
            window
                .global::<riina_ui::KeyBindingSettingsState>()
                .set_key_binding_profile_delete_confirm_open(true);
        }),
        ("settings-plugin-install-dialog", 9, |window| {
            use riina_ui::{
                PluginRepositoryDetails, PluginStoreEntry, PluginStoreLoad, PluginStoreState,
            };
            use slint::{ModelRc, SharedString, StandardListViewItem, VecModel};

            let rows = |names: &[&str]| {
                ModelRc::new(VecModel::from(
                    names
                        .iter()
                        .map(|name| StandardListViewItem::from(SharedString::from(*name)))
                        .collect::<Vec<_>>(),
                ))
            };
            let store = window.global::<PluginStoreState>();
            store.set_repository("example/plugin".into());
            store.set_repository_valid(true);
            store.set_official(rows(&["✓ Online Media", "Userscript", "Online Subtitles"]));
            store.set_community(rows(&["Plugin Sample", "Chapter Tools", "Media Notes"]));
            store.set_community_load(PluginStoreLoad::Loaded);
            store.set_entry(PluginStoreEntry {
                name: "Plugin Sample".into(),
                identifier: "org.example.plugin".into(),
                description: "Add a chapter list to the player.".into(),
                website: "https://github.com/example/plugin".into(),
                installable: true,
                ..Default::default()
            });
            store.set_details(PluginRepositoryDetails {
                name: "example/plugin".into(),
                stars: "15".into(),
                forks: "3".into(),
                issues: "2".into(),
                language: "JavaScript".into(),
                updated: "Nov 12, 2026".into(),
                ..Default::default()
            });
            store.set_details_load(PluginStoreLoad::Loaded);
            window.set_plugin_github_sheet_open(true);
        }),
        ("settings-default-app-dialog", 10, |window| {
            window
                .global::<riina_ui::UtilitySettingsState>()
                .set_utilities_default_audio(false);
            window
                .global::<riina_ui::UtilitySettingsState>()
                .set_utilities_default_app_sheet_open(true);
        }),
    ];
    for (name, page, setup) in cases {
        let window = light_settings(page)?;
        setup(&window);
        window.show()?;
        baselines.verify(name, window.window(), PhysicalSize::new(750, 670))?;
        window.hide()?;
    }
    Ok(())
}
