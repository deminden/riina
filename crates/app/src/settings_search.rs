//! Search only controls currently represented in the Settings UI.
use crate::ui_binding::bind;
use crate::{PreferencesSearchResult, PreferencesWindow};
use riina_ui::{
    SettingsHelpEntry, SettingsHelpText, SettingsSearchChoiceGroup, SettingsSearchChoices,
    layout_settings_search_results,
};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString};
use std::collections::{BTreeMap, BTreeSet};

mod entries;
use entries::{Availability, Entry, Section};

fn page_icon(page_index: i32) -> Image {
    let data: &[u8] = match page_index {
        0 => include_bytes!("../../../assets/icons/settings.svg"),
        1 => include_bytes!("../../../assets/icons/interface.svg"),
        2 => include_bytes!("../../../assets/icons/video-page.svg"),
        3 => include_bytes!("../../../assets/icons/audio-page.svg"),
        4 => include_bytes!("../../../assets/icons/subtitles-page.svg"),
        5 => include_bytes!("../../../assets/icons/network.svg"),
        6 => include_bytes!("../../../assets/icons/control.svg"),
        7 => include_bytes!("../../../assets/icons/keybindings.svg"),
        8 => include_bytes!("../../../assets/icons/advanced.svg"),
        9 => include_bytes!("../../../assets/icons/plugins.svg"),
        _ => include_bytes!("../../../assets/icons/utilities.svg"),
    };
    Image::load_from_svg_data(data).unwrap_or_default()
}

fn normalized_query(query: &str) -> String {
    query
        .replace('　', " ")
        .trim()
        .trim_end_matches(';')
        .trim()
        .to_lowercase()
}

type SearchLabels = BTreeMap<String, slint::SharedString>;

fn translated<'a>(labels: &'a SearchLabels, text: &'a str) -> &'a str {
    labels.get(text).map_or(text, slint::SharedString::as_str)
}

struct IndexedEntry {
    source: Entry,
    row: PreferencesSearchResult,
    titles: String,
    searchable: String,
    descriptions: Vec<String>,
}

impl IndexedEntry {
    fn matches(&self, terms: &[&str], groups: &[&ModelRc<SharedString>]) -> bool {
        if terms.iter().all(|term| self.searchable.contains(term)) {
            return true;
        }
        let matches_alternative = |text: &str| {
            terms
                .iter()
                .all(|term| self.titles.contains(term) || text.contains(term))
        };
        self.descriptions
            .iter()
            .any(|text| matches_alternative(text))
            || groups
                .iter()
                .flat_map(|group| group.iter())
                .any(|label| matches_alternative(&label.to_lowercase()))
    }
}

fn build_index(labels: &SearchLabels, help: &[SettingsHelpEntry]) -> Vec<IndexedEntry> {
    let mut descriptions = BTreeMap::<_, Vec<_>>::new();
    for entry in help {
        descriptions
            .entry((entry.page_index, entry.target.as_str()))
            .or_default()
            .push(entry.description.to_lowercase());
    }
    let mut index = entries::all()
        .enumerate()
        .map(|(target, source)| {
            let title = translated(labels, source.title);
            let parent = source.parent_title(source.title);
            let mut sort_path =
                std::iter::successors(Some(source.title), |&title| source.parent_title(title))
                    .map(|title| translated(labels, title).to_lowercase())
                    .collect::<Vec<_>>();
            // The shorter path sorts first when a group and its descendants match.
            sort_path.reverse();
            let visible_label = match source.title {
                "Platform Materials" => "Translucent Surfaces",
                "Preferred audio languages" => "Preferred languages",
                "Tone mapping algorithm" => "Algorithm",
                "Suppress file-start messages" => "File start",
                "Suppress pause and resume messages" => "Pause / Resume",
                "Suppress seek messages" => "Seek",
                "Suppress speed messages" => "Speed",
                "Subtitle matching mode" => "Auto load",
                "Priority keywords" => "Filename priority keywords",
                "Search paths" => "Also search these directories",
                "Subtitle provider" => "Provider",
                "Automatic subtitle search" => "Search online subtitles automatically",
                "Preferred language" => "Preferred languages",
                _ => source.title,
            };
            let titles = format!(
                "{} {title} {}",
                source.title,
                translated(labels, visible_label)
            )
            .to_lowercase();
            let item = IndexedEntry {
                source,
                row: PreferencesSearchResult {
                    target: target as i32,
                    page_index: source.page_index,
                    page_name: translated(labels, source.page).into(),
                    section_name: translated(labels, source.section.label()).into(),
                    parent_name: parent.map_or("", |title| translated(labels, title)).into(),
                    title: title.into(),
                    ..Default::default()
                },
                // Page and section labels organize results. Titles and aliases match queries.
                searchable: format!("{titles} {}", source.terms.to_lowercase()),
                titles,
                descriptions: descriptions
                    .remove(&(source.page_index, source.title))
                    .unwrap_or_default(),
            };
            let order = (
                source.page_index,
                item.row.section_name.to_lowercase(),
                sort_path,
            );
            (order, item)
        })
        .collect::<Vec<_>>();
    index.sort_by(|(left, _), (right, _)| left.cmp(right));
    index.into_iter().map(|(_, item)| item).collect()
}

#[derive(Clone, Copy, Default)]
struct SearchCapabilities {
    platform_macos: bool,
    live_text_available: bool,
    force_dedicated_gpu_available: bool,
    inactive_pause_available: bool,
    suspend_pause_available: bool,
    subtitle_provider: Option<i32>,
}

impl SearchCapabilities {
    fn for_window(window: &PreferencesWindow) -> Self {
        let general = window.general_settings();
        Self {
            platform_macos: window.get_platform_macos(),
            live_text_available: window.get_live_text_available(),
            force_dedicated_gpu_available: window.get_force_dedicated_gpu_available(),
            inactive_pause_available: general.get_inactive_pause_available(),
            suspend_pause_available: general.get_suspend_pause_available(),
            subtitle_provider: Some(
                window
                    .subtitle_settings()
                    .get_open_subtitles_provider_index(),
            ),
        }
    }

    fn supports(self, entry: &Entry) -> bool {
        match entry.availability {
            Availability::Always => true,
            Availability::MacOnly => self.platform_macos,
            Availability::LiveText => self.live_text_available,
            Availability::DedicatedGpu => self.force_dedicated_gpu_available,
            Availability::InactivePause => self.inactive_pause_available,
            Availability::SuspendPause => self.suspend_pause_available,
            Availability::SubtitleProvider(position) => self
                .subtitle_provider
                .is_none_or(|provider| provider == position),
        }
    }
}

fn localized_results_for_query(
    query: &str,
    index: &[IndexedEntry],
    capabilities: SearchCapabilities,
    option_groups: &[SettingsSearchChoiceGroup],
) -> Vec<PreferencesSearchResult> {
    let query = normalized_query(query);
    if query.is_empty() {
        return Vec::new();
    }

    let terms = query.split_whitespace().collect::<Vec<_>>();
    let mut choices = BTreeMap::<_, Vec<_>>::new();
    for group in option_groups {
        choices
            .entry((group.page_index, group.target.as_str()))
            .or_default()
            .push(&group.labels);
    }
    let matches = index.iter().filter(|item| {
        let groups = choices.get(&(item.source.page_index, item.source.title));
        capabilities.supports(&item.source)
            && item.matches(&terms, groups.map_or(&[], Vec::as_slice))
    });
    let mut seen = BTreeSet::new();

    let mut results = Vec::new();
    let mut active_page = None;
    for item in matches {
        let source = item.source;
        if !seen.insert((source.page_index, source.section, source.title)) {
            continue;
        }
        if active_page != Some(source.page_index) {
            active_page = Some(source.page_index);
            results.push(PreferencesSearchResult {
                target: -1,
                page_index: source.page_index,
                page_name: item.row.page_name.clone(),
                is_header: true,
                icon: page_icon(source.page_index),
                ..Default::default()
            });
        }
        results.push(item.row.clone());
    }
    layout_settings_search_results(&mut results);
    results
}

pub(crate) fn connect(window: &PreferencesWindow) {
    window.set_search_results(riina_ui::row_model(Vec::new()));
    let labels = window
        .global::<riina_ui::SettingsSearchText>()
        .get_captions()
        .iter()
        .map(|caption| (caption.source.to_string(), caption.localized))
        .collect::<SearchLabels>();
    let help = window
        .global::<SettingsHelpText>()
        .get_entries()
        .iter()
        .collect::<Vec<_>>();
    let index = build_index(&labels, &help);
    bind!(
        window(window),
        window,
        on_search_query_changed,
        [],
        |window, query| {
            window.set_selected_search_index(-1);
            let option_groups = window
                .global::<SettingsSearchChoices>()
                .get_groups()
                .iter()
                .collect::<Vec<_>>();
            window.set_search_results(riina_ui::row_model(localized_results_for_query(
                &query,
                &index,
                SearchCapabilities::for_window(&window),
                &option_groups,
            )));
        }
    );

    bind!(
        window(window),
        window,
        on_search_selection_moved,
        [],
        |window, direction| {
            let rows = window.get_search_results();
            let current = usize::try_from(window.get_selected_search_index()).ok();
            let next = next_selectable_index(rows.row_count(), current, direction, |index| {
                rows.row_data(index).is_some_and(|row| !row.is_header)
            });
            window.set_selected_search_index(next.map_or(-1, |index| index as i32));
        }
    );

    bind!(
        window(window),
        window,
        on_search_selection_activated,
        [],
        |window| {
            if let Some(target) = result_target_at(&window, window.get_selected_search_index()) {
                confirm_target(&window, target);
            }
        }
    );

    bind!(
        window(window),
        window,
        on_search_result_previewed,
        [],
        |window, index| {
            if let Some(target) = result_target_at(&window, index)
                && reveal_target(&window, target)
            {
                window.set_selected_search_index(index);
            }
        }
    );

    bind!(
        window(window),
        window,
        on_search_result_activated,
        [],
        |window, target| {
            confirm_target(&window, target);
        }
    );
}

fn result_target_at(window: &PreferencesWindow, index: i32) -> Option<i32> {
    let index = usize::try_from(index).ok()?;
    let result = window.get_search_results().row_data(index)?;
    (!result.is_header).then_some(result.target)
}

fn confirm_target(window: &PreferencesWindow, target: i32) {
    if reveal_target(window, target) {
        window.invoke_dismiss_search_results();
    }
}

fn reveal_target(window: &PreferencesWindow, target: i32) -> bool {
    let Some(entry) = usize::try_from(target)
        .ok()
        .and_then(|index| entries::all().nth(index))
    else {
        return false;
    };
    if !SearchCapabilities::for_window(window).supports(&entry) {
        window.invoke_search_query_changed(window.get_search_query());
        return false;
    }
    let key = match (entry.page_index, entry.section, entry.title) {
        (0 | 5 | 6, _, _) => window
            .get_search_results()
            .iter()
            .find(|row| row.target == target)
            .map_or_else(|| entry.title.into(), |row| row.title),
        (1, Section::OnScreenController, "Auto hide after") => "Controller auto hide".into(),
        (1, Section::OnScreenDisplay, "Auto hide after") => "OSD auto hide".into(),
        _ => entry.title.into(),
    };
    if entry.parent_title(entry.title) == Some("S/PDIF output") {
        window.audio_settings().set_audio_spdif_expanded(true);
    }
    reveal_result_section(window, entry.page_index, entry.section, entry.title);
    window.invoke_highlight_settings_search_row(entry.page_index, key);
    true
}

fn next_selectable_index(
    count: usize,
    current: Option<usize>,
    direction: i32,
    selectable: impl Fn(usize) -> bool,
) -> Option<usize> {
    let current = current.filter(|&index| index < count && selectable(index));
    match direction.signum() {
        1 => (current.map_or(0, |index| index + 1)..count).find(|&index| selectable(index)),
        -1 => (0..current.unwrap_or(count))
            .rev()
            .find(|&index| selectable(index)),
        _ => None,
    }
    .or(current)
}

fn general_target(window: &PreferencesWindow, section: Section, title: &str) -> f32 {
    match section {
        Section::Behavior => match title {
            "Pause"
            | "Enter fullscreen"
            | "Automatically switch to Music Mode"
            | "Show playlist in Music Mode"
            | "Show album artwork in Music Mode" => {
                window
                    .general_settings()
                    .set_when_media_opened_expanded(true);
                window.get_general_media_opened_target()
            }
            "Play when entering fullscreen"
            | "Pause when leaving fullscreen"
            | "Window becomes inactive/active"
            | "Minimized/un-minimized"
            | "Pause when machine goes to sleep" => {
                window
                    .general_settings()
                    .set_pause_resume_when_expanded(true);
                window.get_general_pause_policy_target()
            }
            "Pause/resume when" => window.get_general_pause_policy_target(),
            "Always open media in new window"
            | "Group media in playlist when opening multiple files at once"
            | "Allow opening the same file in multiple windows"
            | "Quit after all windows are closed"
            | "Keep window open after playback finishes"
            | "Use legacy full screen"
            | "Black out other monitors while in full screen" => window.get_general_window_target(),
            "Prevent screen saver" | "Allow screen saver for audio playback" => {
                window.get_general_power_target()
            }
            "Check for updates automatically"
            | "Update check interval"
            | "Receive beta updates" => window.get_general_updates_target(),
            _ => 0.0,
        },
        Section::History => window.get_general_history_target(),
        Section::Playlist => window.get_general_playlist_target(),
        Section::Screenshots => window.get_general_screenshots_target(),
        _ => 0.0,
    }
}

fn reveal_network_result(window: &PreferencesWindow, section: Section, title: &str) {
    let section = match section {
        Section::Network => 1,
        Section::OnlineVideos => 2,
        _ => 0,
    };
    let inset = match title {
        "Seconds to buffer before restarting" => 168.0,
        "Seconds to prefetch" | "Cache buffer size (KiB)" => 240.0,
        "Show throbber when buffering" | "Show throbber when seeking" => 330.0,
        _ => 0.0,
    };
    window.invoke_reveal_network_setting(section, inset);
}

fn reveal_additional_settings(
    window: &PreferencesWindow,
    page: i32,
    section: Section,
    title: &str,
) {
    match page {
        7 => window.invoke_reveal_key_binding_settings(title == "Display raw values"),
        8 => window.invoke_reveal_advanced_setting(match (section, title) {
            (Section::Logging, _) => 1,
            (Section::MpvSettings, "Additional mpv options") => 3,
            (Section::MpvSettings, _) => 2,
            _ => 0,
        }),
        9 => window.set_plugin_scroll_position(0.0),
        10 => window.invoke_reveal_utility_setting(match section {
            Section::RestoreAlerts => 1,
            Section::ClearCache => 2,
            Section::BrowserExtensions => 3,
            _ => 0,
        }),
        _ => {}
    }
}

fn reveal_result_section(window: &PreferencesWindow, page: i32, section: Section, title: &str) {
    if page == 0 {
        let target = general_target(window, section, title);
        window.set_general_scroll_position(target);
    }
    if page == 1 {
        match title {
            "Platform Materials" => window.set_liquid_glass_expanded(true),
            "Suppress file-start messages"
            | "Suppress pause and resume messages"
            | "Suppress seek messages"
            | "Suppress speed messages" => window.set_osd_suppression_expanded(true),
            _ => {}
        }
        window.set_selected_interface_section(match section {
            Section::Window => 1,
            Section::OnScreenController => 2,
            Section::OnScreenDisplay => 3,
            Section::ThumbnailPreview => 4,
            Section::PictureInPicture => 5,
            Section::Accessibility => 6,
            _ => 0,
        });
        let target = match section {
            Section::Window => window.get_interface_window_target(),
            Section::OnScreenController => window.get_interface_osc_target(),
            Section::OnScreenDisplay => window.get_interface_osd_target(),
            Section::ThumbnailPreview => window.get_interface_thumbnail_target(),
            Section::PictureInPicture => window.get_interface_pip_target(),
            Section::Accessibility => window.get_interface_accessibility_target(),
            _ => 0.0,
        };
        window.set_interface_scroll_position(target);
    }
    if page == 2 {
        window.invoke_reveal_video_section(match section {
            Section::LiveText => 1,
            Section::ColorAndHdr => 2,
            _ => 0,
        });
    }
    if page == 4 {
        if section == Section::AutoLoad && matches!(title, "Priority keywords" | "Search paths") {
            window
                .subtitle_settings()
                .set_subtitle_auto_load_advanced_expanded(true);
        }
        if matches!(title, "Other styles" | "Blur" | "Font spacing") {
            window
                .subtitle_settings()
                .set_subtitle_text_advanced_expanded(true);
        }
        window.invoke_reveal_subtitle_section(match section {
            Section::AssSubtitles => 1,
            Section::TextSubtitles => 2,
            Section::Position => 3,
            Section::OnlineSubtitles => 4,
            Section::Other => 5,
            _ => 0,
        });
    }
    if page == 5 {
        reveal_network_result(window, section, title);
    }
    if page == 6 {
        window.invoke_reveal_control_section(match section {
            Section::Mouse => 1,
            Section::Scroll => 2,
            Section::ScrollingSensitivity => 3,
            _ => 0,
        });
    }
    if page == 3 {
        window.invoke_reveal_audio_section(match section {
            Section::Volume => 1,
            Section::Other => 2,
            _ => 0,
        });
    }
    reveal_additional_settings(window, page, section, title);
}

#[cfg(test)]
mod tests;
