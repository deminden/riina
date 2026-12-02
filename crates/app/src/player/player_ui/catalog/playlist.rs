//! Playlist row projection and coalesced metadata refresh.

use crate::{
    CatalogRow, PlayerWindow,
    playlist_metadata::{media, resume, series},
};
use riina_core::{Phase, Playback, sync::lock, time_label};
use riina_ui::{
    PlayerDialogState, PlayerMenuActions, PlayerSidebarState, PlaylistDurationLabels,
    PlaylistInteraction,
};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

#[derive(Default)]
pub(in super::super) struct MetadataSnapshot {
    positions: Option<Arc<resume::Positions>>,
    series: Option<Arc<series::Series>>,
}

pub(in super::super) fn update(app: &PlayerWindow, state: &Playback, metadata: &MetadataSnapshot) {
    let catalog = app.global::<riina_ui::PlayerCatalogState>();
    let current = catalog.get_playlist();
    let expanded: HashMap<_, _> = current
        .iter()
        .filter(|row| row.series_expanded)
        .map(|row| (row.token, row.series_prefix))
        .collect();
    let show_tags = app.get_show_playlist_metadata();
    let observed_duration = state.duration.filter(|seconds| {
        seconds.is_finite()
            && *seconds > 0.0
            && matches!(
                state.phase,
                Phase::Playing | Phase::Paused | Phase::Buffering | Phase::Seeking | Phase::Ended
            )
    });
    if let Some(seconds) = observed_duration
        && let Some(playing) = state.playlist.playing()
        && let Some(source) = media::Source::from_filename(&playing.filename)
    {
        media::remember_duration(source, seconds);
    }
    let interaction = app.global::<PlaylistInteraction>();
    let selection = interaction.get_selected_playlist_tokens();
    let selected_playlist_tokens = selection.iter().collect::<HashSet<_>>();
    let rows = state
        .playlist
        .iter()
        .map(|entry| {
            let token = SharedString::from(entry.id.to_string());
            let file_label = entry.display_name();
            let info = media::Source::from_filename(&entry.filename)
                .map_or_else(Default::default, |source| media::lookup(&source, show_tags));
            let duration = observed_duration
                .filter(|_| entry.playing)
                .or(info.duration);
            let tags = info.tags.as_ref();
            let position = metadata
                .positions
                .as_ref()
                .and_then(|positions| positions.get(&entry.filename).copied());
            let (prefix, episode) = metadata
                .series
                .as_ref()
                .filter(|_| tags.is_none())
                .and_then(|series| series.split_title(&entry.filename, file_label))
                .unwrap_or_default();
            let series_expanded = !prefix.is_empty()
                && expanded
                    .get(&token)
                    .is_some_and(|label| label.as_str() == prefix);
            let selected = selected_playlist_tokens.contains(&token);
            CatalogRow {
                token,
                path: entry.filename.clone().into(),
                series_expanded,
                series_prefix: prefix.into(),
                episode_label: episode.into(),
                label: tags
                    .map_or(file_label, |metadata| metadata.title.as_str())
                    .into(),
                detail: tags
                    .map_or_else(String::new, |metadata| metadata.artist.clone())
                    .into(),
                selected,
                current: entry.current,
                playing: entry.playing,
                duration_label: duration.map_or_else(String::new, duration_label).into(),
                duration_seconds: duration.unwrap_or_default() as f32,
                resume_fraction: resume_fraction(position, duration),
                ..CatalogRow::default()
            }
        })
        .collect::<Vec<_>>();
    let retained = {
        let live_selection = rows
            .iter()
            .filter(|row| row.selected)
            .map(|row| &row.token)
            .collect::<HashSet<_>>();
        selection
            .iter()
            .filter(|token| live_selection.contains(token))
            .collect::<Vec<_>>()
    };
    if current.row_count() == rows.len()
        && current
            .iter()
            .zip(&rows)
            .all(|(old, new)| old.token == new.token)
    {
        for (index, (old, new)) in current.iter().zip(rows).enumerate() {
            if old != new {
                current.set_row_data(index, new);
            }
        }
    } else if let Some(model) = current.as_any().downcast_ref::<VecModel<CatalogRow>>()
        && keeps_surviving_order(&current, &rows)
    {
        let dragged = interaction.get_playlist_drag_token();
        if !dragged.is_empty() && !rows.iter().any(|row| row.token == dragged) {
            interaction.invoke_cancel_playlist_drag();
        }
        // Publish one complete snapshot. Visible slots reconcile by ID, so
        // this preserves the row instance that holds focus or the pointer.
        model.set_vec(rows);
        catalog.set_playlist_revision(catalog.get_playlist_revision().wrapping_add(1));
    } else {
        let focused = interaction.get_focused_playlist_token();
        let restore_focus = !focused.is_empty()
            && app
                .global::<PlayerSidebarState>()
                .get_visible_catalog_pane()
                == 4
            && !app.global::<PlayerDialogState>().get_dialog_open()
            && rows.iter().any(|row| row.token == focused);
        interaction.set_rebuild_focus_target(if restore_focus {
            focused
        } else {
            SharedString::default()
        });
        catalog.set_playlist(slint::ModelRc::new(slint::VecModel::from(rows)));
    }
    if retained.len() != selection.row_count() {
        interaction.set_selected_playlist_tokens(ModelRc::new(VecModel::from(retained)));
    }
    refresh_duration_summary(app);
}

fn keeps_surviving_order(current: &ModelRc<CatalogRow>, rows: &[CatalogRow]) -> bool {
    let old_tokens = current.iter().map(|row| row.token).collect::<Vec<_>>();
    let old_ids = old_tokens.iter().collect::<HashSet<_>>();
    let new_ids = rows.iter().map(|row| &row.token).collect::<HashSet<_>>();
    let retained_old = old_tokens.iter().filter(|token| new_ids.contains(*token));
    let retained_new = rows
        .iter()
        .map(|row| &row.token)
        .filter(|token| old_ids.contains(*token));
    retained_old.eq(retained_new)
}

fn resume_fraction(position: Option<f64>, duration: Option<f64>) -> f32 {
    match (position, duration) {
        (Some(position), Some(duration))
            if position.is_finite() && duration.is_finite() && duration > 0.0 =>
        {
            (position / duration).clamp(0.0, 1.0) as f32
        }
        _ => 0.0,
    }
}

fn duration_label(seconds: f64) -> String {
    // IINA rounds half down at whole-second precision.
    time_label(Some((seconds - 0.5).ceil().max(0.0)))
}

pub(super) fn refresh_duration_summary(app: &PlayerWindow) {
    let catalog = app.global::<riina_ui::PlayerCatalogState>();
    catalog.set_playlist_duration_labels(duration_labels(catalog.get_playlist().iter()));
}

fn duration_labels(mut rows: impl Iterator<Item = CatalogRow>) -> PlaylistDurationLabels {
    let Some(first) = rows.next() else {
        return PlaylistDurationLabels::default();
    };
    let (mut total, mut selected) = (0.0, None);
    for row in std::iter::once(first).chain(rows) {
        if row.duration_label.is_empty() {
            return PlaylistDurationLabels::default();
        }
        let duration = f64::from(row.duration_seconds);
        total += duration;
        if row.selected {
            *selected.get_or_insert(0.0) += duration;
        }
    }
    PlaylistDurationLabels {
        total: duration_label(total).into(),
        selected: selected.map_or_else(SharedString::default, |time| duration_label(time).into()),
    }
}

pub(in super::super) struct MetadataRefresh {
    _timer: Rc<slint::Timer>,
    _subscription: crate::playlist_metadata::Subscription,
    sources: Rc<Sources>,
}

impl MetadataRefresh {
    pub(in super::super) fn snapshot(&self, playback: &Playback) -> MetadataSnapshot {
        self.sources.snapshot(playback)
    }
}

struct Sources {
    resume: resume::Reader,
    series: series::Cache,
}

impl Sources {
    fn snapshot(&self, playback: &Playback) -> MetadataSnapshot {
        MetadataSnapshot {
            positions: self.resume.positions(playback),
            series: if playback.explicit_playlist {
                None
            } else {
                lock(&self.series).clone()
            },
        }
    }
}

pub(in super::super) fn install_metadata_refresh(
    app: &PlayerWindow,
    playback: crate::PlaybackStore,
    preferences: &Path,
    series: series::Cache,
) -> MetadataRefresh {
    let timer = Rc::new(slint::Timer::default());
    let weak = app.as_weak();
    let demand = std::cell::RefCell::new(media::Demand::default());
    let sources = Rc::new(Sources {
        resume: resume::Reader::new(preferences.with_file_name("watch-later")),
        series,
    });
    let reader = sources.clone();
    timer.start(
        slint::TimerMode::SingleShot,
        Duration::from_millis(300),
        move || {
            let Some(app) = weak.upgrade() else { return };
            let snapshot = lock(&playback).clone();
            reader.resume.refresh(&app, &snapshot);
            update(&app, &snapshot, &reader.snapshot(&snapshot));
            let sources = if app.get_prefetch_playlist_durations() {
                snapshot
                    .playlist
                    .iter()
                    .filter_map(|entry| media::Source::from_filename(&entry.filename))
                    .collect()
            } else {
                Vec::new()
            };
            demand.borrow_mut().update(sources);
            app.global::<PlayerMenuActions>()
                .invoke_video_menu_changed();
        },
    );
    let weak = app.as_weak();
    app.global::<PlaylistInteraction>()
        .on_toggle_series_prefix(move |token| {
            if let Some(app) = weak.upgrade() {
                toggle_series_prefix(&app, &token);
            }
        });
    let weak_timer = Rc::downgrade(&timer);
    app.on_refresh_playlist_metadata(move || {
        if let Some(timer) = weak_timer.upgrade() {
            super::super::features::wake_timer(&timer);
        }
    });
    let weak_app = app.as_weak();
    let delivery = crate::background::CoalescedUiCallback::default();
    let subscription = crate::playlist_metadata::subscribe(move || {
        delivery.post(|| {
            let weak = weak_app.clone();
            move || {
                if let Some(app) = weak.upgrade()
                    && (app.get_show_playlist_metadata() || app.get_prefetch_playlist_durations())
                    && app
                        .global::<riina_ui::PlayerCatalogState>()
                        .get_playlist()
                        .row_count()
                        > 0
                {
                    app.invoke_refresh_playlist_metadata();
                }
            }
        });
    });
    MetadataRefresh {
        _timer: timer,
        _subscription: subscription,
        sources,
    }
}

fn toggle_series_prefix(app: &PlayerWindow, token: &str) {
    let rows = app.global::<riina_ui::PlayerCatalogState>().get_playlist();
    if let Some((index, mut row)) = rows
        .iter()
        .enumerate()
        .find(|(_, row)| row.token.as_str() == token && !row.series_prefix.is_empty())
    {
        row.series_expanded = !row.series_expanded;
        rows.set_row_data(index, row);
    }
}

#[cfg(test)]
mod metadata_tests;
