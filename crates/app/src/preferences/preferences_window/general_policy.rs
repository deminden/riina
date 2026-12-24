//! Collect and restore the General tab's playback and opening policy.

use super::refresh::refresh;
use crate::{
    PlayerWindow, PreferencesWindow,
    preferences::{model::SectionError, section_fields::FieldGlobal},
};
use riina_core::{ActionAfterLaunch, DefaultRepeatMode, Preferences};

pub(super) fn install_open_policy(window: &PreferencesWindow, saved: &Preferences) {
    let general = window.general_settings();
    general.set_allow_multiple_windows(saved.allow_multiple_windows);
    general.set_group_simultaneous_opens_in_playlist(saved.group_simultaneous_opens_in_playlist);
    general.set_allow_duplicate_players(saved.allow_duplicate_players);
}

/// Apply the saved policy to a player.
pub(crate) fn install_player(app: &PlayerWindow, saved: &Preferences) {
    Policy::from_profile(saved).restore(app);
}

preference_fields! {
    /// General playback and opening switches with the same name in the profile,
    /// the Settings window and the player.
    pub(super) struct PolicyFlags {
        pause_when_open: bool => get_pause_when_open, set_pause_when_open;
        play_when_entering_fullscreen: bool =>
            get_play_when_entering_fullscreen,
            set_play_when_entering_fullscreen;
        pause_when_leaving_fullscreen: bool =>
            get_pause_when_leaving_fullscreen,
            set_pause_when_leaving_fullscreen;
        use_legacy_fullscreen: bool => get_use_legacy_fullscreen, set_use_legacy_fullscreen;
        black_out_other_monitors: bool =>
            get_black_out_other_monitors,
            set_black_out_other_monitors;
        pause_when_inactive: bool => get_pause_when_inactive, set_pause_when_inactive;
        pause_when_minimized: bool => get_pause_when_minimized, set_pause_when_minimized;
        pause_when_goes_to_sleep: bool =>
            get_pause_when_goes_to_sleep,
            set_pause_when_goes_to_sleep;
        quit_when_no_opened_window: bool =>
            get_quit_when_no_opened_window,
            set_quit_when_no_opened_window;
        keep_open_on_file_end: bool => get_keep_open_on_file_end, set_keep_open_on_file_end;
        playlist_auto_play_next: bool => get_playlist_auto_play_next, set_playlist_auto_play_next;
        playlist_auto_add: bool => get_playlist_auto_add, set_playlist_auto_add;
        playlist_show_metadata: bool => get_playlist_show_metadata, set_playlist_show_metadata;
        playlist_show_metadata_in_music_mode: bool =>
            get_playlist_show_metadata_in_music_mode,
            set_playlist_show_metadata_in_music_mode;
        auto_repeat: bool => get_auto_repeat, set_auto_repeat;
        fullscreen_when_open: bool => get_fullscreen_when_open, set_fullscreen_when_open;
        resume_last_position: bool => get_resume_last_position, set_resume_last_position;
        record_playback_history: bool => get_record_playback_history, set_record_playback_history;
        record_recent_files: bool => get_record_recent_files, set_record_recent_files;
        track_all_files_in_recent_open_menu: bool =>
            get_track_all_files_in_recent_open_menu,
            set_track_all_files_in_recent_open_menu;
    }
    globals: riina_ui::GeneralSettingsState<'_>, riina_ui::PlayerPreferences<'_>
}

pub(super) struct Policy {
    pub(super) flags: PolicyFlags,
    default_repeat_mode: i32,
    launch_action: i32,
}

pub(super) struct Draft {
    pub(super) previous: Policy,
    pub(super) selected: Policy,
    repeat_mode: DefaultRepeatMode,
    launch_action: ActionAfterLaunch,
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn read_profile(
    window: &PreferencesWindow,
    preferences: &mut Preferences,
) -> Result<(), SectionError> {
    Draft::parse(Policy::from_profile(preferences), window)?.put(preferences);
    Ok(())
}

impl Draft {
    pub(super) fn read(app: &PlayerWindow, window: &PreferencesWindow) -> Option<Self> {
        Self::parse(Policy::from_player(app), window)
            .inspect_err(|message| {
                super::changes::report_rejected(app, window, message);
                refresh(window, app);
            })
            .ok()
    }

    fn parse(previous: Policy, window: &PreferencesWindow) -> Result<Self, SectionError> {
        let selected = Policy::from_window(window);
        let repeat_mode = DefaultRepeatMode::from_index(selected.default_repeat_mode)
            .ok_or("Choose a valid default repeat mode")?;
        let launch_action = ActionAfterLaunch::from_index(selected.launch_action)
            .ok_or("Choose a valid launch action")?;
        Ok(Self {
            previous,
            selected,
            repeat_mode,
            launch_action,
        })
    }

    pub(super) fn put(&self, preferences: &mut Preferences) {
        preferences.action_after_launch = self.launch_action;
        preferences.default_repeat_mode = self.repeat_mode;
        self.selected.flags.put(preferences);
    }
}

impl Policy {
    pub(super) fn from_player(app: &PlayerWindow) -> Self {
        let player_preferences = app.player_preferences();
        Self {
            flags: player_preferences.read_fields(),
            default_repeat_mode: player_preferences.get_default_repeat_mode_index(),
            launch_action: player_preferences.get_launch_action_index(),
        }
    }

    pub(super) fn from_profile(saved: &Preferences) -> Self {
        Self {
            flags: PolicyFlags::from_profile(saved),
            default_repeat_mode: saved.default_repeat_mode.index(),
            launch_action: saved.action_after_launch.index(),
        }
    }

    pub(super) fn install_window(&self, window: &PreferencesWindow) {
        let general = window.general_settings();
        general.write_fields(&self.flags);
        general.set_monitor_blackout_available(crate::platform::display_blackout::available());
        let has_power_and_focus_events = cfg!(any(
            target_os = "linux",
            target_os = "macos",
            target_os = "windows"
        ));
        general.set_inactive_pause_available(has_power_and_focus_events);
        general.set_suspend_pause_available(has_power_and_focus_events);
        general.set_default_repeat_mode_index(self.default_repeat_mode);
        general.set_launch_action_index(self.launch_action);
    }

    fn from_window(window: &PreferencesWindow) -> Self {
        let general = window.general_settings();
        Self {
            flags: general.read_fields(),
            default_repeat_mode: general.get_default_repeat_mode_index(),
            launch_action: general.get_launch_action_index(),
        }
    }

    pub(super) fn project_open_policy(&self, app: &PlayerWindow) {
        let player_preferences = app.player_preferences();
        player_preferences.set_pause_when_open(self.flags.pause_when_open);
        player_preferences.set_fullscreen_when_open(self.flags.fullscreen_when_open);
        player_preferences.set_resume_last_position(self.flags.resume_last_position);
        player_preferences.set_record_playback_history(self.flags.record_playback_history);
        player_preferences.set_launch_action_index(self.launch_action.clamp(0, 2));
    }

    pub(super) fn restore(&self, app: &PlayerWindow) {
        let player_preferences = app.player_preferences();
        player_preferences.write_fields(&self.flags);
        player_preferences.set_default_repeat_mode_index(self.default_repeat_mode);
        player_preferences.set_launch_action_index(self.launch_action);
    }
}
