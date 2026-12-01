//! Open the shared desktop popup for the recognized line that requested it.
use super::capture::FrameKey;
use crate::{
    PlaybackStore, PlayerWindow,
    platform::playlist_menu::{self, Entry, Target},
};
use riina_core::{Phase, sync::lock};
use riina_ui::{
    ApplicationMenuText, LiveTextMenuAction, LiveTextMenuCommand, LiveTextRegion,
    PlayerRenderedVideo,
};
use slint::{ComponentHandle, LogicalPosition, Model, ModelRc, Timer};
use std::time::Duration;

struct Line {
    index: i32,
    regions: ModelRc<LiveTextRegion>,
    open_request: i32,
    frame: FrameKey,
}

impl Line {
    fn current(&self, app: &PlayerWindow, playback: &PlaybackStore) -> bool {
        if !app.get_observe_live_text()
            || self.open_request != app.get_media_request_generation()
            || self.regions != app.global::<PlayerRenderedVideo>().get_live_text_regions()
        {
            return false;
        }
        let state = lock(playback);
        state.phase == Phase::Paused
            && !state.seeking
            && self.frame == FrameKey::from_playback(&state)
    }

    fn select(&self, app: &PlayerWindow, action: LiveTextMenuAction) {
        let rendering = app.global::<PlayerRenderedVideo>();
        rendering.set_live_text_menu_command(LiveTextMenuCommand {
            row: self.index,
            action,
            revision: rendering
                .get_live_text_menu_command()
                .revision
                .wrapping_add(1),
        });
    }
}

pub(super) fn install(app: &PlayerWindow, playback: PlaybackStore) {
    let weak = app.as_weak();
    app.global::<PlayerRenderedVideo>()
        .on_request_live_text_menu(move |index, can_copy, x, y| {
            let Some(app) = weak.upgrade() else { return };
            let regions = app.global::<PlayerRenderedVideo>().get_live_text_regions();
            if usize::try_from(index).map_or(true, |index| index >= regions.row_count()) {
                return;
            }
            let line = Line {
                index,
                regions,
                open_request: app.get_media_request_generation(),
                frame: FrameKey::from_playback(&lock(&playback)),
            };
            let owner = weak.clone();
            let playback = playback.clone();
            // Native menus can run a nested event loop that delivers window input.
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(app) = owner.upgrade()
                    && line.current(&app, &playback)
                {
                    show(&app, line, playback, can_copy, LogicalPosition::new(x, y));
                }
            });
        });
}

fn show(
    app: &PlayerWindow,
    line: Line,
    playback: PlaybackStore,
    can_copy: bool,
    position: LogicalPosition,
) {
    let labels = app.global::<ApplicationMenuText>();
    let entries = [
        (labels.get_copy(), LiveTextMenuAction::Copy, can_copy),
        (labels.get_select_all(), LiveTextMenuAction::SelectAll, true),
    ]
    .into_iter()
    .map(|(title, action, enabled)| Entry::Item {
        title: title.into(),
        shortcut: String::new(),
        enabled,
        checkable: false,
        checked: false,
        target: Target::Action(action),
    })
    .collect();
    let weak = app.as_weak();
    playlist_menu::popup(
        app,
        position,
        app.global::<PlayerRenderedVideo>()
            .get_live_text_menu_label()
            .as_str(),
        entries,
        move |action| {
            if let Some(app) = weak.upgrade()
                && line.current(&app, &playback)
            {
                line.select(&app, action);
            }
        },
    );
}
