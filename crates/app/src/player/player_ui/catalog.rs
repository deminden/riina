//! Playlist, track and audio-device models follow native observations.
use super::{PlayerContext, bind, playlist_actions};
use crate::{
    CatalogRow, CatalogSelection, MenuCatalogRow, PlayerWindow,
    platform::language::{LanguageNames, TrackLabels, track_menu_title},
};
use riina_core::{Command, Playback, Track, TrackKind};
use riina_ui::PlayerMenuActions;
use slint::{ComponentHandle, Model};
use std::collections::HashSet;
pub(super) mod playlist;

pub(super) fn install_catalog_selection(app: &PlayerWindow, context: &PlayerContext) {
    riina_ui::bind_caption_text(app);
    riina_ui::bind_track_list_lookup(app);
    riina_ui::bind_playlist_viewports(app);
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_select_item,
        |ctx, category, token| {
            if category == CatalogSelection::Chapter {
                super::chapters::activate(&ctx, token.as_str(), false);
                return;
            }
            if category == CatalogSelection::Playlist {
                if let Some(app) = ctx.app() {
                    playlist_actions::play_entry(&app, ctx.commands(), token.as_str());
                }
                return;
            }
            ctx.activity();
            match selection_command(category, token.as_str()) {
                Ok(command) => ctx.send(command),
                Err(error) => ctx.report(error),
            }
        }
    );
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_select_chapter_menu,
        |ctx, token| super::chapters::activate(&ctx, token.as_str(), true)
    );
}

fn selection_command(category: CatalogSelection, token: &str) -> Result<Command, String> {
    use CatalogSelection::{
        AudioTrack, Chapter, Playlist, PrimarySubtitle, SecondarySubtitle, Unknown, VideoTrack,
    };
    let track = |kind| parse_track_id(token).map(|id| Command::SelectTrack { kind, id });
    match category {
        AudioTrack => track(TrackKind::Audio),
        PrimarySubtitle => track(TrackKind::Sub),
        VideoTrack => track(TrackKind::Video),
        SecondarySubtitle => parse_track_id(token).map(Command::SelectSecondarySubtitle),
        Unknown | Chapter | Playlist => return Err("Unknown track selection category".into()),
    }
    .map_err(|error| error.to_string())
}

fn parse_track_id(token: &str) -> Result<Option<i64>, std::num::ParseIntError> {
    // Track IDs can exceed the exact numeric range of Slint's float properties.
    if token == "no" {
        Ok(None)
    } else {
        token.parse().map(Some)
    }
}

pub(super) fn install_playlist_selection(app: &PlayerWindow, selected: &[slint::SharedString]) {
    let current = app.global::<riina_ui::PlayerCatalogState>().get_playlist();
    let selected: HashSet<_> = selected.iter().collect();
    for (index, mut row) in current.iter().enumerate() {
        let is_selected = selected.contains(&row.token);
        if row.selected != is_selected {
            // Replacing the model also replaces the row that grabbed the pointer.
            row.selected = is_selected;
            current.set_row_data(index, row);
        }
    }
    playlist::refresh_duration_summary(app);
}

pub(super) fn selected_playlist_paths(app: &PlayerWindow, clicked_token: &str) -> Vec<String> {
    selected_playlist_rows(app, clicked_token)
        .into_iter()
        .map(|row| row.path.to_string())
        .collect()
}

pub(super) fn selected_playlist_rows(app: &PlayerWindow, clicked_token: &str) -> Vec<CatalogRow> {
    let rows = app.global::<riina_ui::PlayerCatalogState>().get_playlist();
    playlist_row_targets(app, &rows, clicked_token).map_or_else(Vec::new, |(_, indices)| {
        indices
            .into_iter()
            .filter_map(|index| rows.row_data(index))
            .collect()
    })
}

pub(super) fn playlist_row_targets(
    app: &PlayerWindow,
    rows: &slint::ModelRc<CatalogRow>,
    clicked_token: &str,
) -> Option<(usize, Vec<usize>)> {
    if clicked_token.is_empty() {
        return None;
    }
    let clicked = rows
        .iter()
        .position(|row| row.token.as_str() == clicked_token)?;
    let selected = app
        .global::<riina_ui::PlaylistInteraction>()
        .get_selected_playlist_tokens()
        .iter()
        .collect::<std::collections::BTreeSet<_>>();
    let clicked_token = slint::SharedString::from(clicked_token);
    let indices = if selected.contains(&clicked_token) {
        rows.iter()
            .enumerate()
            .filter_map(|(index, row)| selected.contains(&row.token).then_some(index))
            .collect()
    } else {
        vec![clicked]
    };
    Some((clicked, indices))
}

pub(super) fn selected_playlist_ids(
    app: &PlayerWindow,
    clicked_token: &str,
) -> Result<Vec<i64>, String> {
    let selected = app
        .global::<riina_ui::PlaylistInteraction>()
        .get_selected_playlist_tokens()
        .iter()
        .map(|token| token.to_string())
        .collect::<Vec<_>>();
    let selected = if selected.iter().any(|token| token == clicked_token) {
        selected
    } else {
        vec![clicked_token.to_owned()]
    };
    selected
        .iter()
        .map(|token| token.parse::<i64>().map_err(|error| error.to_string()))
        .collect()
}

pub(super) fn playlist_paste_anchor(app: &PlayerWindow) -> Result<Option<i64>, String> {
    let selected = app
        .global::<riina_ui::PlaylistInteraction>()
        .get_selected_playlist_tokens()
        .iter()
        .collect::<HashSet<_>>();
    let rows = app.global::<riina_ui::PlayerCatalogState>().get_playlist();
    rows.iter()
        .find(|row| selected.contains(&row.token))
        .or_else(|| rows.row_data(0))
        .map(|row| {
            row.token
                .parse()
                .map_err(|_| "The playlist item is no longer available".into())
        })
        .transpose()
}

fn audio_device_menu_rows(state: &Playback) -> Vec<MenuCatalogRow> {
    state
        .audio_devices
        .iter()
        .filter(|device| {
            device.name == "auto"
                || state.audio_output.as_deref().is_none_or(|driver| {
                    device
                        .name
                        .split_once('/')
                        .is_none_or(|(device_driver, _)| device_driver == driver)
                })
        })
        .map(|device| MenuCatalogRow {
            token: device.name.clone().into(),
            label: if device.description.trim().is_empty() {
                device.name.clone().into()
            } else {
                device.description.clone().into()
            },
            selected: state.audio_device.as_deref() == Some(device.name.as_str()),
        })
        .collect()
}

pub(super) fn update_catalog(
    app: &PlayerWindow,
    state: &Playback,
    metadata: &playlist::MetadataSnapshot,
) {
    update_tracks(app, state);
    playlist::update(app, state, metadata);
    if app.get_prefetch_playlist_durations() {
        app.invoke_refresh_playlist_metadata();
    }
}

fn update_tracks(app: &PlayerWindow, state: &Playback) {
    app.set_downloaded_subtitle_save_available(
        crate::file_actions::downloaded_subtitle_path(state).is_some(),
    );
    app.global::<riina_ui::PlaybackAudioState>()
        .set_has_active_audio_track(
            state
                .tracks
                .iter()
                .any(|track| track.kind == TrackKind::Audio && track.is_primary_selected()),
        );
    app.global::<riina_ui::PlaybackAudioState>()
        .set_audio_device_menu_rows(slint::ModelRc::new(slint::VecModel::from(
            audio_device_menu_rows(state),
        )));
    let languages = LanguageNames::current();
    let labels = TrackLabels::from_ui(app.global::<riina_ui::TrackText>());
    for kind in [TrackKind::Video, TrackKind::Audio, TrackKind::Sub] {
        let (model, selected_index) = track_rows(&state.tracks, kind, 0, &languages, &labels);
        match kind {
            TrackKind::Video => {
                let video = app.global::<riina_ui::PlaybackVideoState>();
                video.set_video_track_selected_index(selected_index);
                video.set_video_tracks(model);
            }
            TrackKind::Audio => {
                app.global::<riina_ui::PlaybackAudioState>()
                    .set_audio_track_selected_index(selected_index);
                app.global::<riina_ui::PlaybackAudioState>()
                    .set_audio_tracks(model);
            }
            TrackKind::Sub => {
                app.global::<riina_ui::PlaybackSubtitleState>()
                    .set_subtitle_track_selected_index(selected_index);
                app.global::<riina_ui::PlaybackSubtitleState>()
                    .set_subtitle_tracks(model);
            }
        }
    }
    let (model, selected_index) = track_rows(&state.tracks, TrackKind::Sub, 1, &languages, &labels);
    let subtitle = app.global::<riina_ui::PlaybackSubtitleState>();
    subtitle.set_secondary_subtitle_track_selected_index(selected_index);
    subtitle.set_secondary_subtitle_tracks(model);
}

fn track_rows(
    tracks: &[Track],
    kind: TrackKind,
    lane: i64,
    languages: &LanguageNames,
    labels: &TrackLabels,
) -> (slint::ModelRc<CatalogRow>, i32) {
    let mut rows = vec![CatalogRow {
        token: "no".into(),
        label: labels.none.as_str().into(),
        menu_label: labels.none.as_str().into(),
        ..CatalogRow::default()
    }];
    rows.extend(
        tracks
            .iter()
            .filter(|track| track.kind == kind)
            .map(|track| {
                let title = labels.title(track);
                let language = languages.display_name(track.lang.as_deref());
                let menu_language = if track.lang.as_deref() == Some("und") {
                    ""
                } else {
                    language.as_str()
                };
                CatalogRow {
                    token: track.id.to_string().into(),
                    menu_label: track_menu_title(track.id, menu_language, &title).into(),
                    label: title.into(),
                    language: language.into(),
                    selected: track.selected && track.main_selection == Some(lane),
                    ..CatalogRow::default()
                }
            }),
    );
    let selected_index = rows.iter().position(|row| row.selected).unwrap_or(0);
    rows[0].selected = selected_index == 0;
    (
        slint::ModelRc::new(slint::VecModel::from(rows)),
        selected_index as i32,
    )
}

#[cfg(test)]
#[test]
fn localized_tracks_keep_caption_and_selection_in_both_subtitle_lanes()
-> Result<(), Box<dyn std::error::Error>> {
    use riina_ui::PlaybackSubtitleState;
    use serde_json::json;

    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let track_title = "Original — 日本語";
    let state = Playback {
        phase: riina_core::Phase::Paused,
        tracks: vec![
            serde_json::from_value(json!({
                "id": 3, "type": "sub", "codec": "subrip", "default": true, "lang": "und",
                "selected": true, "main-selection": 0
            }))?,
            serde_json::from_value(json!({
                "id": 7, "type": "sub", "title": track_title, "lang": "ja",
                "selected": true, "main-selection": 1
            }))?,
        ]
        .into(),
        ..Playback::default()
    };
    let files = crate::plugin_files::PluginFiles::temporary("org.example.localized-tracks");
    for (locale, none, untitled) in [
        ("en", "<None>", "No Title (subrip, Default)"),
        ("ru", "<Нет>", "Без названия (subrip, По умолчанию)"),
        ("ar", "<بلا مسار>", "بلا عنوان (subrip, افتراضي)"),
    ] {
        slint::select_bundled_translation(locale)?;
        update_tracks(&app, &state);
        let subtitles = app.global::<PlaybackSubtitleState>();
        let primary = subtitles.get_subtitle_tracks();
        let secondary = subtitles.get_secondary_subtitle_tracks();
        for rows in [&primary, &secondary] {
            let empty = rows.row_data(0).ok_or("Missing None row")?;
            let default = rows.row_data(1).ok_or("Missing default subtitle row")?;
            let titled = rows.row_data(2).ok_or("Missing titled subtitle row")?;
            assert_eq!(empty.label, none);
            assert_eq!(empty.menu_label, none);
            assert_eq!(default.label, untitled);
            assert_eq!(default.menu_label, format!("#3 {untitled}"));
            assert_eq!(titled.label, track_title);
            assert!(!titled.language.is_empty());
            assert_eq!(
                titled.menu_label,
                format!("#7 [{}] {track_title}", titled.language)
            );
        }
        assert!(primary.row_data(1).unwrap().selected);
        assert!(!secondary.row_data(1).unwrap().selected);
        assert!(!primary.row_data(2).unwrap().selected);
        assert!(secondary.row_data(2).unwrap().selected);

        let labels = TrackLabels::from_ui(app.global::<riina_ui::TrackText>());
        files.set_player_context(crate::plugin_snapshot::player_file_context(
            &state,
            &[],
            &[],
            &labels,
        ));
        let tracks = files.core_status_property("subtitle.tracks")?.unwrap();
        assert_eq!(tracks[0]["formattedTitle"], format!("#3 {untitled}"));
        assert!(tracks[0]["title"].is_null());
        assert_eq!(tracks[1]["title"], track_title);
    }
    slint::select_bundled_translation("en")?;
    Ok(())
}

pub(super) fn install_track_cycles(app: &PlayerWindow, context: &PlayerContext) {
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_cycle_audio_track,
        Command::CycleTrack(TrackKind::Audio)
    );
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_cycle_subtitle_track,
        Command::CycleTrack(TrackKind::Sub)
    );
    bind!(
        context,
        app.global::<PlayerMenuActions>(),
        on_cycle_video_track,
        Command::CycleTrack(TrackKind::Video)
    );
}

#[cfg(test)]
mod audio_device_menu_tests {
    use super::audio_device_menu_rows;
    use riina_core::{Playback, audio_preferences::OutputDevice};

    #[test]
    fn device_menu_uses_native_ids_and_marks_the_observed_selection() {
        let state = Playback {
            audio_output: Some("wasapi".into()),
            audio_device: Some("wasapi/{speaker-id}".into()),
            audio_devices: vec![
                OutputDevice {
                    name: "auto".into(),
                    description: "Autoselect device".into(),
                },
                OutputDevice {
                    name: "wasapi/{speaker-id}".into(),
                    description: "Speakers (USB Audio)".into(),
                },
                OutputDevice {
                    name: "dsound/{speaker-id}".into(),
                    description: "Incompatible DirectSound device".into(),
                },
            ]
            .into(),
            ..Playback::default()
        };
        let rows = audio_device_menu_rows(&state);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].token.as_str(), "auto");
        assert!(!rows[0].selected);
        assert_eq!(rows[1].token.as_str(), "wasapi/{speaker-id}");
        assert_eq!(rows[1].label.as_str(), "Speakers (USB Audio)");
        assert!(rows[1].selected);
    }

    #[test]
    fn device_menu_uses_native_id_when_description_is_missing() {
        let state = Playback {
            audio_devices: vec![OutputDevice {
                name: "wasapi/{speaker-id}".into(),
                description: "  ".into(),
            }]
            .into(),
            ..Playback::default()
        };
        let rows = audio_device_menu_rows(&state);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label.as_str(), "wasapi/{speaker-id}");
    }
}
