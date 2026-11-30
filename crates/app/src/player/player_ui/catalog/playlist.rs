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
                language: "".into(),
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
                playing: entry.current,
                duration_label: duration.map_or_else(String::new, duration_label).into(),
                duration_seconds: duration.unwrap_or_default() as f32,
                resume_fraction: resume_fraction(position, duration),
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
mod metadata_tests {
    use super::*;

    #[test]
    fn playlist_keyboard_activation_follows_the_focused_entry_after_a_reorder()
    -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        for music_mode in [false, true] {
            exercise_reorder_focus(music_mode)?;
        }
        Ok(())
    }

    fn exercise_reorder_focus(music_mode: bool) -> Result<(), slint::PlatformError> {
        use i_slint_backend_testing::ElementHandle;
        use riina_ui::{CatalogSelection, PlayerMusicModeState};
        use slint::platform::{Key, WindowEvent};
        use std::cell::RefCell;

        let app = PlayerWindow::new()?;
        riina_ui::bind_playlist_viewports(&app);
        app.set_loaded(true);
        app.global::<riina_ui::PlayerPreferences>()
            .set_disable_animations(true);
        let sidebar = app.global::<PlayerSidebarState>();
        sidebar.set_playlist_at_leading(false);
        sidebar.set_sidebar(4);
        let music = app.global::<PlayerMusicModeState>();
        music.set_music_mode(music_mode);
        music.set_music_mode_show_playlist(music_mode);
        music.set_music_mode_show_album_art(false);
        app.window().set_size(slint::PhysicalSize::new(760, 510));
        app.show()?;
        let mut state = Playback {
            phase: Phase::Paused,
            playlist: [(1, "One".to_owned()), (2, "Two".to_owned())]
                .into_iter()
                .chain((3..=2048).map(|id| (id, format!("Clip {id}"))))
                .map(|(id, title)| riina_core::PlaylistEntry {
                    id,
                    filename: format!("{title}.mkv"),
                    title: Some(title),
                    current: id == 1,
                    playing: id == 1,
                })
                .collect::<Vec<_>>()
                .into(),
            ..Playback::default()
        };
        let selected = Rc::new(RefCell::new(None));
        let observed = selected.clone();
        app.global::<PlayerMenuActions>()
            .on_select_item(move |kind, token| {
                *observed.borrow_mut() = Some((kind, token));
            });
        let flush = slint::platform::update_timers_and_animations;
        let press = |text: SharedString| {
            app.window()
                .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            app.window()
                .dispatch_event(WindowEvent::KeyReleased { text });
            flush();
        };
        update(&app, &state, &MetadataSnapshot::default());
        flush();
        i_slint_backend_testing::testing_backend::mock_elapsed_time(4);
        flush();
        let catalog = app.global::<riina_ui::PlayerCatalogState>();
        let slots = || {
            if music_mode {
                catalog.get_music_playlist_slots()
            } else {
                catalog.get_trailing_playlist_slots()
            }
        };
        assert!(slots().row_count() < 40);
        assert!(!slots().iter().any(|row| row.token == "2048"));
        let label = if music_mode { "Two" } else { "Two, Two.mkv" };
        ElementHandle::find_by_accessible_label(&app, label)
            .next()
            .unwrap()
            .invoke_accessible_default_action();
        flush();
        let interaction = app.global::<PlaylistInteraction>();
        assert_eq!(interaction.get_focused_playlist_token(), "2");
        press(Key::Return.into());
        assert_eq!(
            selected.take(),
            Some((CatalogSelection::Playlist, "2".into()))
        );

        press(Key::End.into());
        assert_eq!(interaction.get_focused_playlist_token(), "2048");
        assert!(slots().row_count() < 40);
        let viewport = if music_mode {
            sidebar.get_music_list_drop_viewport()
        } else {
            sidebar.get_trailing_list_drop_viewport()
        };
        assert!(viewport.content_y < -50_000.0);
        press(Key::Home.into());
        assert_eq!(interaction.get_focused_playlist_token(), "1");
        press(Key::DownArrow.into());
        assert_eq!(interaction.get_focused_playlist_token(), "2");

        exercise_bulk_insert(&app, &mut state, label);
        assert!(slots().row_count() < 40);
        press(Key::Return.into());
        assert_eq!(
            selected.take(),
            Some((CatalogSelection::Playlist, "2".into()))
        );

        let mut rows = state.playlist.to_vec();
        rows.rotate_left(2);
        state.playlist = rows.into();
        update(&app, &state, &MetadataSnapshot::default());
        flush();
        press(Key::Return.into());
        assert_eq!(
            selected.take(),
            Some((CatalogSelection::Playlist, "2".into()))
        );
        assert!(slots().row_count() < 40);
        Ok(())
    }

    fn exercise_bulk_insert(app: &PlayerWindow, state: &mut Playback, label: &str) {
        use i_slint_backend_testing::ElementHandle;
        use riina_ui::PlayerSidebarActions;
        use slint::{
            LogicalPosition,
            platform::{PointerEventButton, WindowEvent},
        };
        use std::cell::RefCell;

        let catalog = app.global::<riina_ui::PlayerCatalogState>();
        let current = catalog.get_playlist();
        let source = current.clone();
        let actions = app.global::<PlayerSidebarActions>();
        actions.on_select_playlist_row(move |index, _, _| {
            let row = source.row_data(usize::try_from(index).unwrap()).unwrap();
            ModelRc::new(VecModel::from(vec![row.token]))
        });
        let drop_tokens = Rc::new(RefCell::new(None));
        let observed = drop_tokens.clone();
        actions.on_reorder_playlist(move |tokens, _| {
            observed.replace(Some(tokens.iter().collect::<Vec<_>>()));
        });
        let row = ElementHandle::find_by_accessible_label(app, label)
            .next()
            .unwrap();
        let origin = row.absolute_position();
        let start = LogicalPosition::new(origin.x + 32.0, origin.y + 10.0);
        let end = LogicalPosition::new(start.x, start.y + 16.0);
        let pointer = |event| app.window().dispatch_event(event);
        let flush = slint::platform::update_timers_and_animations;
        pointer(WindowEvent::PointerPressed {
            position: start,
            button: PointerEventButton::Left,
        });
        pointer(WindowEvent::PointerMoved { position: end });
        flush();
        let interaction = app.global::<PlaylistInteraction>();
        assert!(interaction.get_playlist_drag_active());
        assert_eq!(interaction.get_playlist_drag_token(), "2");

        let mut rows = state.playlist.to_vec();
        rows.splice(
            1..1,
            (2049..=6144).map(|id| riina_core::PlaylistEntry {
                id,
                filename: format!("Inserted {id}.mkv"),
                title: None,
                current: false,
                playing: false,
            }),
        );
        state.playlist = rows.into();
        update(app, state, &MetadataSnapshot::default());
        flush();
        assert!(catalog.get_playlist() == current);
        assert_eq!(current.row_count(), 6144);
        assert_eq!(current.row_data(4097).unwrap().token, "2");
        assert!(interaction.get_playlist_drag_active());
        assert_eq!(interaction.get_focused_playlist_token(), "2");

        pointer(WindowEvent::PointerReleased {
            position: end,
            button: PointerEventButton::Left,
        });
        flush();
        assert_eq!(drop_tokens.take(), Some(vec![SharedString::from("2")]));
        assert!(!interaction.get_playlist_drag_active());

        interaction.set_playlist_drag_token("3".into());
        interaction.set_playlist_drag_active(true);
        let mut rows = state.playlist.to_vec();
        rows.retain(|entry| entry.id != 3);
        state.playlist = rows.into();
        update(app, state, &MetadataSnapshot::default());
        assert!(!interaction.get_playlist_drag_active());
        assert!(interaction.get_playlist_drag_token().is_empty());
    }

    #[test]
    fn playlist_duration_summary_requires_every_item_and_tracks_the_selection()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        slint::select_bundled_translation("en")?;
        let catalog = app.global::<riina_ui::PlayerCatalogState>();
        let row = |seconds: f32, selected| CatalogRow {
            duration_label: duration_label(f64::from(seconds)).into(),
            duration_seconds: seconds,
            selected,
            ..CatalogRow::default()
        };
        let publish = |first, second| {
            catalog.set_playlist(ModelRc::new(VecModel::from(vec![first, second])));
            refresh_duration_summary(&app);
        };
        publish(row(5.5, true), row(3.0, false));
        for (locale, selected, total) in [
            ("en", "0:05 of 0:08 selected", "0:08 in total"),
            ("ru", "Выбрано 0:05 из 0:08", "Всего 0:08"),
            (
                "ar",
                "تم تحديد \u{2066}0:05\u{2069} من \u{2066}0:08\u{2069}",
                "الإجمالي \u{2066}0:08\u{2069}",
            ),
        ] {
            slint::select_bundled_translation(locale)?;
            publish(row(5.5, true), row(3.0, false));
            assert_eq!(catalog.get_playlist_duration_summary(), selected);
            publish(row(5.5, false), row(3.0, false));
            assert_eq!(catalog.get_playlist_duration_summary(), total);
        }
        publish(row(5.5, false), CatalogRow::default());
        assert!(catalog.get_playlist_duration_summary().is_empty());
        slint::select_bundled_translation("en")?;
        Ok(())
    }

    #[test]
    fn a_played_stream_keeps_its_duration_after_advancing_to_another_row()
    -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        let entries = [
            "https://media.example/clip.mkv?part=one",
            "https://media.example/clip.mkv?part=two",
        ]
        .into_iter()
        .enumerate()
        .map(|(index, filename)| riina_core::PlaylistEntry {
            id: i64::try_from(index).unwrap(),
            filename: filename.into(),
            title: None,
            current: index == 0,
            playing: index == 0,
        })
        .collect::<Vec<_>>();
        let mut state = Playback {
            phase: Phase::Playing,
            duration: Some(13.0),
            playlist: entries.into(),
            ..Playback::default()
        };
        let catalog = app.global::<riina_ui::PlayerCatalogState>();
        update(&app, &state, &MetadataSnapshot::default());
        assert_eq!(
            catalog.get_playlist().row_data(0).unwrap().duration_label,
            "0:13"
        );
        assert!(catalog.get_playlist_duration_summary().is_empty());

        let mut rows = state.playlist.to_vec();
        for row in &mut rows {
            row.current = !row.current;
            row.playing = !row.playing;
        }
        state.playlist = rows.into();
        state.duration = Some(9.0);
        update(&app, &state, &MetadataSnapshot::default());
        assert_eq!(
            catalog.get_playlist().row_data(0).unwrap().duration_label,
            "0:13"
        );
        assert_eq!(catalog.get_playlist_duration_summary(), "0:22 in total");
        Ok(())
    }

    #[test]
    fn saved_progress_stays_with_the_media_across_row_moves_and_duration_changes()
    -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        let directory = riina_test_support::TempDir::new("playlist-resume-rows").unwrap();
        let path = directory.path().join("resume.mkv");
        let filename = path.to_string_lossy().into_owned();
        let watched = riina_core::PlaylistEntry {
            id: 1,
            filename: filename.clone(),
            title: None,
            current: true,
            playing: true,
        };
        let unreadable = riina_core::PlaylistEntry {
            id: 2,
            filename: directory
                .path()
                .join("unknown.mkv")
                .to_string_lossy()
                .into_owned(),
            title: None,
            current: false,
            playing: false,
        };
        let positions =
            resume::Positions::from([(filename, 5.0), (unreadable.filename.clone(), 5.0)]);
        let mut state = Playback {
            phase: Phase::Paused,
            position: Some(2.0),
            duration: Some(10.0),
            playlist: vec![watched.clone(), unreadable.clone()].into(),
            ..Playback::default()
        };
        let rows = || {
            app.global::<riina_ui::PlayerCatalogState>()
                .get_playlist()
                .iter()
                .map(|row| (row.token.to_string(), row.resume_fraction))
                .collect::<Vec<_>>()
        };

        let metadata = MetadataSnapshot {
            positions: Some(Arc::new(positions)),
            ..MetadataSnapshot::default()
        };
        update(&app, &state, &metadata);
        assert_eq!(rows(), [("1".into(), 0.5), ("2".into(), 0.0)]);
        state.playlist = vec![unreadable, watched].into();
        state.duration = Some(3.0);
        update(&app, &state, &metadata);
        assert_eq!(rows(), [("2".into(), 0.0), ("1".into(), 1.0)]);
        update(&app, &state, &MetadataSnapshot::default());
        assert_eq!(rows(), [("2".into(), 0.0), ("1".into(), 0.0)]);
        Ok(())
    }

    #[test]
    fn expanding_an_episode_preserves_its_full_title_and_survives_reordering()
    -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        let paths = [
            "Show name - 1.avi",
            "Show name - 2.avi",
            "Show name - 3.avi",
        ]
        .map(str::to_owned);
        let entries = paths
            .iter()
            .enumerate()
            .map(|(index, filename)| riina_core::PlaylistEntry {
                id: i64::try_from(index).unwrap(),
                filename: filename.clone(),
                title: None,
                current: false,
                playing: false,
            })
            .collect::<Vec<_>>();
        let mut state = Playback {
            playlist: entries.into(),
            ..Playback::default()
        };
        let metadata = MetadataSnapshot {
            series: Some(Arc::new(series::Series::from_files(&paths))),
            ..MetadataSnapshot::default()
        };
        let row = |index| {
            app.global::<riina_ui::PlayerCatalogState>()
                .get_playlist()
                .row_data(index)
                .unwrap()
        };
        update(&app, &state, &metadata);
        assert_eq!(row(0).series_prefix.as_str(), "Show name - ");
        assert_eq!(row(0).label.as_str(), paths[0]);
        assert_eq!(row(0).episode_label.as_str(), "1.avi");
        assert!(!row(0).series_expanded);
        toggle_series_prefix(&app, "0");
        assert!(row(0).series_expanded);
        assert!(!row(1).series_expanded);
        let mut rows = state.playlist.to_vec();
        rows.swap(0, 2);
        state.playlist = rows.into();
        update(&app, &state, &metadata);
        assert_eq!(row(2).token.as_str(), "0");
        assert!(row(2).series_expanded);
        let mut rows = state.playlist.to_vec();
        rows[2].title = Some("Custom display title".into());
        state.playlist = rows.into();
        update(&app, &state, &metadata);
        assert_eq!(row(2).label.as_str(), "Custom display title");
        assert!(row(2).series_prefix.is_empty());
        Ok(())
    }

    #[test]
    fn metadata_refresh_coalesces_changes_into_one_tick() -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        let refresh = install_metadata_refresh(
            &app,
            crate::PlaybackStore::default(),
            Path::new("preferences.json"),
            series::Cache::default(),
        );
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(300));
        assert!(!refresh._timer.running());

        let preferences = app.global::<riina_ui::PlayerPreferences>();
        preferences.set_playlist_show_metadata(false);
        i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
        assert!(!refresh._timer.running());

        preferences.set_playlist_show_metadata(true);
        preferences.set_playlist_show_metadata_in_music_mode(false);
        i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
        assert!(app.get_show_playlist_metadata());
        assert!(refresh._timer.running());
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(299));
        app.invoke_refresh_playlist_metadata();
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
        assert!(!refresh._timer.running());
        Ok(())
    }
}
