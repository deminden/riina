//! Search only controls currently represented in the Settings UI.
use crate::{
    GeneralSettingsState, PreferencesSearchResult, PreferencesWindow, SubtitleSettingsState,
    VideoSettingsState,
};
use riina_ui::{
    SettingsHelpEntry, SettingsHelpText, SettingsSearchChoiceGroup, SettingsSearchChoices,
    layout_settings_search_results,
};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::collections::{BTreeMap, BTreeSet};

mod entries;
use entries::{ENTRIES, Entry};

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
    source: &'static Entry,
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
    let mut index = ENTRIES
        .iter()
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
                    section_name: translated(labels, source.section).into(),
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
        let general = window.global::<GeneralSettingsState>();
        Self {
            platform_macos: window.get_platform_macos(),
            live_text_available: window.get_live_text_available(),
            force_dedicated_gpu_available: window.get_force_dedicated_gpu_available(),
            inactive_pause_available: general.get_inactive_pause_available(),
            suspend_pause_available: general.get_suspend_pause_available(),
            subtitle_provider: Some(
                window
                    .global::<SubtitleSettingsState>()
                    .get_open_subtitles_provider_index(),
            ),
        }
    }

    fn supports(self, entry: &Entry) -> bool {
        match entry.title {
            "Load ICC profile" | "Use legacy full screen" => self.platform_macos,
            "Live Text" => self.live_text_available,
            "Force dedicated GPU" => self.force_dedicated_gpu_available,
            "Window becomes inactive/active" => self.inactive_pause_available,
            "Pause when machine goes to sleep" => self.suspend_pause_available,
            "OpenSubtitles API key" => self.subtitle_provider.is_none_or(|provider| provider == 0),
            "Assrt.net token" => self.subtitle_provider.is_none_or(|provider| provider == 1),
            _ => true,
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
        capabilities.supports(item.source)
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
    window.set_search_results(ModelRc::new(VecModel::from(Vec::new())));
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
    let weak = window.as_weak();
    window.on_search_query_changed(move |query| {
        if let Some(window) = weak.upgrade() {
            window.set_selected_search_index(-1);
            let option_groups = window
                .global::<SettingsSearchChoices>()
                .get_groups()
                .iter()
                .collect::<Vec<_>>();
            window.set_search_results(ModelRc::new(VecModel::from(localized_results_for_query(
                &query,
                &index,
                SearchCapabilities::for_window(&window),
                &option_groups,
            ))));
        }
    });

    let weak = window.as_weak();
    window.on_search_selection_moved(move |direction| {
        let Some(window) = weak.upgrade() else { return };
        let rows = window.get_search_results();
        let current = usize::try_from(window.get_selected_search_index()).ok();
        let next = next_selectable_index(rows.row_count(), current, direction, |index| {
            rows.row_data(index).is_some_and(|row| !row.is_header)
        });
        window.set_selected_search_index(next.map_or(-1, |index| index as i32));
    });

    let weak = window.as_weak();
    window.on_search_selection_activated(move || {
        let Some(window) = weak.upgrade() else { return };
        if let Some(target) = result_target_at(&window, window.get_selected_search_index()) {
            confirm_target(&window, target);
        }
    });

    let weak = window.as_weak();
    window.on_search_result_previewed(move |index| {
        let Some(window) = weak.upgrade() else { return };
        if let Some(target) = result_target_at(&window, index)
            && reveal_target(&window, target)
        {
            window.set_selected_search_index(index);
        }
    });

    let weak = window.as_weak();
    window.on_search_result_activated(move |target| {
        if let Some(window) = weak.upgrade() {
            confirm_target(&window, target);
        }
    });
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
        .and_then(|index| ENTRIES.get(index))
    else {
        return false;
    };
    if !SearchCapabilities::for_window(window).supports(entry) {
        window.invoke_search_query_changed(window.get_search_query());
        return false;
    }
    let key = match (entry.page_index, entry.section, entry.title) {
        (0 | 5 | 6, _, _) => window
            .get_search_results()
            .iter()
            .find(|row| row.target == target)
            .map_or_else(|| entry.title.into(), |row| row.title),
        (1, "On-Screen Controller", "Auto hide after") => "Controller auto hide".into(),
        (1, "On-Screen Display", "Auto hide after") => "OSD auto hide".into(),
        _ => entry.title.into(),
    };
    if entry.parent_title(entry.title) == Some("S/PDIF output") {
        window
            .global::<crate::AudioSettingsState>()
            .set_audio_spdif_expanded(true);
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

fn general_target(window: &PreferencesWindow, section: &str, title: &str) -> f32 {
    match section {
        "Behavior" => match title {
            "Pause"
            | "Enter fullscreen"
            | "Automatically switch to Music Mode"
            | "Show playlist in Music Mode"
            | "Show album artwork in Music Mode" => {
                window
                    .global::<GeneralSettingsState>()
                    .set_when_media_opened_expanded(true);
                window.get_general_media_opened_target()
            }
            "Play when entering fullscreen"
            | "Pause when leaving fullscreen"
            | "Window becomes inactive/active"
            | "Minimized/un-minimized"
            | "Pause when machine goes to sleep" => {
                window
                    .global::<GeneralSettingsState>()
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
        "History" => window.get_general_history_target(),
        "Playlist" => window.get_general_playlist_target(),
        "Screenshots" => window.get_general_screenshots_target(),
        _ => 0.0,
    }
}

fn reveal_network_result(window: &PreferencesWindow, section: &str, title: &str) {
    let section = match section {
        "Network" => 1,
        "Online Videos (yt-dlp)" => 2,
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

fn reveal_additional_settings(window: &PreferencesWindow, page: i32, section: &str, title: &str) {
    match page {
        7 => window.invoke_reveal_key_binding_settings(title == "Display raw values"),
        8 => window.invoke_reveal_advanced_setting(match (section, title) {
            ("Logging", _) => 1,
            ("mpv Settings", "Additional mpv options") => 3,
            ("mpv Settings", _) => 2,
            _ => 0,
        }),
        9 => window.set_plugin_scroll_position(0.0),
        10 => window.invoke_reveal_utility_setting(match section {
            "Restore Alerts" => 1,
            "Clear Cache" => 2,
            "Browser Extensions" => 3,
            _ => 0,
        }),
        _ => {}
    }
}

fn reveal_result_section(window: &PreferencesWindow, page: i32, section: &str, title: &str) {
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
            "Window" => 1,
            "On-Screen Controller" => 2,
            "On-Screen Display" => 3,
            "Thumbnail Preview" => 4,
            "Picture-in-Picture" => 5,
            "Accessibility" => 6,
            _ => 0,
        });
        let target = match section {
            "Window" => window.get_interface_window_target(),
            "On-Screen Controller" => window.get_interface_osc_target(),
            "On-Screen Display" => window.get_interface_osd_target(),
            "Thumbnail Preview" => window.get_interface_thumbnail_target(),
            "Picture-in-Picture" => window.get_interface_pip_target(),
            "Accessibility" => window.get_interface_accessibility_target(),
            _ => 0.0,
        };
        window.set_interface_scroll_position(target);
    }
    if page == 2 {
        let video = window.global::<VideoSettingsState>();
        let target = match title {
            "Number of threads" => 52.0,
            "Hardware decoder" => 125.0,
            "Force dedicated GPU" => window.get_video_dedicated_gpu_y(),
            "Live Text" => window.get_video_live_text_y(),
            "Load ICC profile" => window.get_video_color_card_y(),
            "Enable HDR mode" => window.get_video_hdr_card_y(),
            _ => window.get_video_tone_mapping_card_y(),
        };
        if matches!(
            title,
            "Tone Mapping"
                | "Override target peak"
                | "Tone mapping algorithm"
                | "Override tone-mapping parameter"
        ) {
            video.set_tone_mapping_expanded(true);
        }
        window.invoke_reveal_video_setting(target);
    }
    if page == 4 {
        if section == "Auto Load" && matches!(title, "Priority keywords" | "Search paths") {
            window
                .global::<crate::SubtitleSettingsState>()
                .set_subtitle_auto_load_advanced_expanded(true);
        }
        if matches!(title, "Other styles" | "Blur" | "Font spacing") {
            window
                .global::<crate::SubtitleSettingsState>()
                .set_subtitle_text_advanced_expanded(true);
        }
        window.invoke_reveal_subtitle_section(match section {
            "ASS Subtitles" => 1,
            "Text Subtitles" => 2,
            "Position" => 3,
            "Online Subtitles" => 4,
            "Other" => 5,
            _ => 0,
        });
    }
    if page == 5 {
        reveal_network_result(window, section, title);
    }
    if page == 6 {
        window.invoke_reveal_control_section(match section {
            "Mouse" => 1,
            "Scroll" => 2,
            "Scrolling sensitivity" => 3,
            _ => 0,
        });
    }
    if page == 3 {
        window.invoke_reveal_audio_section(match section {
            "Volume" => 1,
            "Other" => 2,
            _ => 0,
        });
    }
    reveal_additional_settings(window, page, section, title);
}

#[cfg(test)]
mod tests;
