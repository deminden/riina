//! Owned plugin snapshots keep history persistence outside the JavaScript host.
use crate::{
    platform::language::{LanguageNames, TrackLabels},
    playback_history::{PlaybackHistoryState, playback_media_url},
    plugin_files::PluginPlayerFileContext,
};
use riina_core::{Phase, Playback, Track, TrackKind, sync::lock};
use std::{
    cell::OnceCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// The player session a playback snapshot belongs to and what it needs.
pub(crate) struct ObservedSession<'a> {
    pub(crate) session_id: u64,
    pub(crate) record_history: bool,
    /// Present when the player has a plugin host.
    pub(crate) plugin_lists: Option<&'a PluginLists>,
}

/// The recent files and history last given to plugins. Playback updates arrive
/// many times a second, while these lists change only when media opens.
#[derive(Default)]
pub(crate) struct PluginLists(Mutex<ListValues>);

#[derive(Default)]
struct ListValues {
    recent_source: Vec<riina_core::RecentMedia>,
    recent: Arc<Vec<serde_json::Value>>,
    history_revision: Option<u64>,
    history: Arc<Vec<serde_json::Value>>,
}

pub(crate) fn observe_playback(
    playback: &Playback,
    recent_documents: &Mutex<Vec<riina_core::RecentMedia>>,
    history: &Arc<Mutex<PlaybackHistoryState>>,
    session: ObservedSession<'_>,
    track_labels: &TrackLabels,
) -> (Option<PluginPlayerFileContext>, Option<String>) {
    let ObservedSession {
        session_id,
        record_history,
        plugin_lists,
    } = session;
    let mut lists = plugin_lists.map(|lists| lock(&lists.0));
    // History actions also refresh plugin snapshots. Release history before
    // acquiring recent media so those two paths cannot invert their locks.
    let (entries, error) = {
        let mut history = lock(history);
        history.observe(session_id, playback, record_history);
        let revision = Some(history.revision());
        let entries = lists
            .as_mut()
            .filter(|lists| lists.history_revision != revision)
            .map(|lists| {
                lists.history_revision = revision;
                history.entries().to_vec()
            });
        (entries, history.take_persistence_error())
    };
    crate::playback_history::save_in_background(history);
    let context = lists.map(|mut lists| {
        if let Some(entries) = entries {
            lists.history = playback_history_values(&entries).into();
        }
        let recent = lock(recent_documents);
        if lists.recent_source != *recent {
            lists.recent_source.clone_from(&recent);
            lists.recent = recent_document_values(&recent).into();
        }
        drop(recent);
        playback_context(
            playback,
            lists.recent.clone(),
            lists.history.clone(),
            track_labels,
        )
    });
    (context, error)
}

impl PluginPlayerFileContext {
    fn from_playback(playback: &Playback, track_labels: &TrackLabels) -> Self {
        let current_media = playback
            .playlist
            .current()
            .map(|entry| entry.filename.clone());
        let current_directory = current_media
            .as_deref()
            .and_then(|filename| Path::new(filename).parent())
            .filter(|path| path.is_absolute())
            .map(Path::to_path_buf);
        let external_tracks = playback
            .tracks
            .iter()
            .filter_map(|track| {
                let alias = match track.kind {
                    TrackKind::Video => "@video",
                    TrackKind::Audio => "@audio",
                    TrackKind::Sub => "@sub",
                };
                let path = track.external_filename.as_deref()?;
                Some((format!("{alias}/{}", track.id), PathBuf::from(path)))
            })
            .collect();
        let video = playback.video.as_ref();
        let is_network_resource = current_media
            .as_deref()
            .is_some_and(riina_core::media_reference::is_network_url_candidate);
        let languages = OnceCell::new();
        let serialize = |track: &Track| {
            track_to_json(
                track,
                languages.get_or_init(LanguageNames::current),
                track_labels,
            )
        };
        let tracks = |kind| {
            playback
                .tracks
                .iter()
                .filter(|track| track.kind == kind)
                .map(serialize)
                .collect::<serde_json::Value>()
        };
        let current_track =
            |kind| selected_track(playback, kind, 0).map_or(serde_json::Value::Null, serialize);
        let properties = BTreeMap::from([
            ("paused".into(), serde_json::json!(playback.paused)),
            (
                "idle".into(),
                serde_json::json!(current_media.is_none() || playback.phase == Phase::Stopped),
            ),
            ("position".into(), finite_json(playback.position)),
            ("duration".into(), finite_json(playback.duration)),
            ("speed".into(), finite_json(Some(playback.speed))),
            (
                "videoWidth".into(),
                video.map_or(serde_json::Value::Null, |video| serde_json::json!(video.w)),
            ),
            (
                "videoHeight".into(),
                video.map_or(serde_json::Value::Null, |video| serde_json::json!(video.h)),
            ),
            (
                "isNetworkResource".into(),
                serde_json::json!(is_network_resource),
            ),
            (
                "url".into(),
                current_media
                    .as_ref()
                    .and_then(|value| playback_media_url(value))
                    .map_or(serde_json::Value::Null, |value| serde_json::json!(value)),
            ),
            ("title".into(), serde_json::json!(playback.title.as_str())),
            (
                "audio.id".into(),
                selected_track_id(playback, TrackKind::Audio, 0),
            ),
            (
                "audio.delay".into(),
                serde_json::json!(playback.audio_delay),
            ),
            ("audio.volume".into(), serde_json::json!(playback.volume)),
            ("audio.muted".into(), serde_json::json!(playback.muted)),
            ("audio.tracks".into(), tracks(TrackKind::Audio)),
            ("audio.currentTrack".into(), current_track(TrackKind::Audio)),
            (
                "subtitle.id".into(),
                selected_track_id(playback, TrackKind::Sub, 0),
            ),
            (
                "subtitle.secondID".into(),
                selected_track_id(playback, TrackKind::Sub, 1),
            ),
            (
                "subtitle.delay".into(),
                serde_json::json!(playback.subtitle_delay),
            ),
            ("subtitle.tracks".into(), tracks(TrackKind::Sub)),
            (
                "subtitle.currentTrack".into(),
                current_track(TrackKind::Sub),
            ),
            (
                "video.id".into(),
                selected_track_id(playback, TrackKind::Video, 0),
            ),
            ("video.tracks".into(), tracks(TrackKind::Video)),
            ("video.currentTrack".into(), current_track(TrackKind::Video)),
        ]);
        let chapters = playback
            .chapters
            .iter()
            .map(|chapter| {
                serde_json::json!({
                    "title": chapter.title,
                    "start": finite_json(Some(chapter.time)),
                })
            })
            .collect();
        Self::new(current_directory, external_tracks).with_core_snapshot(properties, chapters)
    }
}

fn selected_track_id(playback: &Playback, kind: TrackKind, lane: i64) -> serde_json::Value {
    let id = selected_track(playback, kind, lane)
        .map(|track| track.id)
        // IINA's integer track getter leaves zero when mpv reports "no".
        .or_else(|| playback.phase.has_loaded_file().then_some(0));
    serde_json::json!(id)
}

fn selected_track(playback: &Playback, kind: TrackKind, lane: i64) -> Option<&Track> {
    playback.tracks.iter().find(|track| {
        track.kind == kind && track.selected && track.main_selection.unwrap_or(0) == lane
    })
}

fn track_to_json(
    track: &Track,
    languages: &LanguageNames,
    labels: &TrackLabels,
) -> serde_json::Value {
    serde_json::json!({
        "id": track.id,
        "title": track.title,
        "formattedTitle": languages.track_title(track, labels),
        "lang": track.lang,
        "codec": track.codec,
        "isDefault": track.is_default,
        "isForced": track.forced,
        "isSelected": track.selected,
        "isExternal": track.external,
        "demuxW": track.width,
        "demuxH": track.height,
        "demuxChannelCount": track.channels,
        "demuxChannels": track.channel_layout,
        "demuxSamplerate": track.sample_rate,
        "demuxFPS": track.frame_rate,
    })
}

fn finite_json(value: Option<f64>) -> serde_json::Value {
    value
        .filter(|value| value.is_finite())
        .map_or(serde_json::Value::Null, |value| serde_json::json!(value))
}

pub(crate) fn player_file_context(
    playback: &Playback,
    recent_documents: &[riina_core::RecentMedia],
    history: &[riina_core::playback_history::Entry],
    track_labels: &TrackLabels,
) -> PluginPlayerFileContext {
    playback_context(
        playback,
        recent_document_values(recent_documents).into(),
        playback_history_values(history).into(),
        track_labels,
    )
}

fn playback_context(
    playback: &Playback,
    recent_documents: Arc<Vec<serde_json::Value>>,
    history: Arc<Vec<serde_json::Value>>,
    track_labels: &TrackLabels,
) -> PluginPlayerFileContext {
    PluginPlayerFileContext::from_playback(playback, track_labels)
        .with_playlist(playback)
        .with_media_generation(playback.generation)
        .with_media_phase(playback.phase)
        .with_mpv_events(playback.mpv_events.clone())
        .with_core_version(version_snapshot(playback.mpv_version.as_deref()))
        .with_recent_documents(recent_documents)
        .with_playback_history(history)
}

pub(crate) fn version_snapshot(mpv_version: Option<&str>) -> serde_json::Value {
    serde_json::json!({
        "iina": env!("CARGO_PKG_VERSION"),
        "build": option_env!("RIINA_BUILD_NUMBER").unwrap_or("development"),
        "mpv": mpv_version,
    })
}

pub(crate) fn recent_document_values(
    recent_media: &[riina_core::RecentMedia],
) -> Vec<serde_json::Value> {
    recent_media
        .iter()
        .filter_map(|media| {
            let url = playback_media_url(&media.path)?;
            let parsed = url::Url::parse(&url).ok()?;
            let name = media_url_name(&parsed)?;
            Some(serde_json::json!({"name": name, "url": url}))
        })
        .collect()
}

pub(crate) fn playback_history_values(
    entries: &[riina_core::playback_history::Entry],
) -> Vec<serde_json::Value> {
    entries
        .iter()
        .filter_map(|entry| {
            let url = playback_media_url(&entry.path)?;
            let parsed = url::Url::parse(&url).ok()?;
            let name = media_url_name(&parsed)?;
            Some(serde_json::json!({
                "name": name,
                "url": url,
                "date": entry.date_ms,
                "progress": finite_json(entry.progress),
                "duration": entry.duration,
            }))
        })
        .collect()
}

fn media_url_name(url: &url::Url) -> Option<String> {
    url.to_file_path()
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .or_else(|| {
            url.path_segments()
                .and_then(Iterator::last)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
        })
}

#[cfg(test)]
mod tests;
