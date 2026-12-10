//! Short accessors for the Slint globals the application reads most often.
//!
//! Each window gets one method per global. A method is callable only on the
//! windows whose component contains that global.
use crate::generated::*;
use slint_runtime::{ComponentHandle, Global};

macro_rules! global_accessors {
    (windows: $($window:ident),+; globals: $($method:ident: $global:ident;)+) => {
        global_accessors!(@windows [$($method $global)+] $($window)+);
    };
    (@windows $globals:tt) => {};
    (@windows $globals:tt $window:ident $($rest:ident)*) => {
        global_accessors!(@window $window $globals);
        global_accessors!(@windows $globals $($rest)*);
    };
    (@window $window:ident [$($method:ident $global:ident)+]) => {
        impl $window {
            $(
                pub fn $method<'a>(&'a self) -> $global<'a>
                where
                    $global<'a>: Global<'a, Self>,
                {
                    self.global()
                }
            )+
        }
    };
}

global_accessors! {
    windows:
        AboutWindow, FontPicker, LogViewerWindow, MediaInspectorWindow, MediaOpenErrorWindow,
        NativeVideoHost, OnlineSubtitlesWindow, OpenUrlWindow, PictureInPictureWindow,
        PlaybackHistoryWindow, PlayerWindow, PluginDeveloperTool, PluginInteractionWindow,
        PluginStandaloneWindow, PreferencesWindow, ReleaseHighlightsWindow, UpdateWindow,
        VideoFilterDecoderWindow, VideoFiltersWindow, WelcomeWindow;
    globals:
            menu_actions: PlayerMenuActions;
            player_preferences: PlayerPreferences;
            control_actions: PlayerControlActions;
            music_mode_state: PlayerMusicModeState;
            sidebar_state: PlayerSidebarState;
            subtitle_settings: SubtitleSettingsState;
            dialog_state: PlayerDialogState;
            crop_state: PlayerCropState;
            general_settings: GeneralSettingsState;
            controls_state: PlayerControlsState;
            catalog_state: PlayerCatalogState;
            sidebar_actions: PlayerSidebarActions;
            layout_state: PlayerLayoutState;
            playlist_interaction: PlaylistInteraction;
            appearance: PlayerAppearance;
            key_binding_settings: KeyBindingSettingsState;
            osd_state: PlayerOsdState;
            audio_settings: AudioSettingsState;
            rendered_video: PlayerRenderedVideo;
            timeline_state: PlaybackTimelineState;
            playback_audio: PlaybackAudioState;
            advanced_settings: AdvancedSettingsState;
            playback_subtitles: PlaybackSubtitleState;
            playback_video: PlaybackVideoState;
            network_settings: NetworkSettingsState;
            window_sizing: WindowSizingSettings;
            toolbar_settings: ToolbarSettings;
            input_controls: InputControlSettings;
}
