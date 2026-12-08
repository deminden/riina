//! Decode the playback settings form in the order its errors are shown.

use super::{general, read_or_refresh};
use crate::{
    PlayerWindow, PreferencesWindow,
    preferences::model::{PreferenceModel, PreferenceSection, SectionError},
};
use riina_core::{
    Command, Preferences, advanced_preferences, audio_preferences, control_preferences,
    hdr_preferences, key_bindings,
    network_preferences::{Cache, Connection, OnlineVideos},
};
use riina_mpv::CommandSender;

pub(super) struct Draft {
    previous_cache: Cache,
    cache: Cache,
    network: Connection,
    audio: audio_preferences::Settings,
    previous_audio: audio_preferences::Settings,
    audio_edits: Vec<audio_preferences::LiveOption>,
    tone_mapping: hdr_preferences::Settings,
    pub(super) previous_tone_mapping: hdr_preferences::Settings,
    tone_mapping_changed: bool,
    video_threads: u32,
    previous_video_threads: u32,
    video_threads_changed: bool,
    force_dedicated_gpu: bool,
    force_dedicated_gpu_changed: bool,
    controls: control_preferences::Settings,
    key_bindings: key_bindings::Settings,
    advanced: advanced_preferences::Settings,
    advanced_changed: bool,
    audio_restart_required: bool,
    proxy_restart_required: bool,
    extractor_path_restart_required: bool,
    previous_online_videos: OnlineVideos,
    online_videos: OnlineVideos,
}

#[derive(Default)]
pub(super) struct Applied {
    end_policy: bool,
    tone_mapping: bool,
    video_threads: bool,
    audio: bool,
}

impl Draft {
    pub(super) fn read(
        app: &PlayerWindow,
        window: &PreferencesWindow,
        model: &PreferenceModel,
        saved: &Preferences,
        baseline: &Preferences,
    ) -> Option<Self> {
        let previous_cache = read_or_refresh(
            crate::network_cache_preferences::current_player(app),
            app,
            window,
        )?;
        let cache = read_or_refresh(model.read_section::<Cache>(window), app, window)?;
        let network = read_or_refresh(model.read_section::<Connection>(window), app, window)?;
        let audio = read_or_refresh(
            model.read_section::<audio_preferences::Settings>(window),
            app,
            window,
        )?;
        let tone_mapping = match model.read_section::<hdr_preferences::Settings>(window) {
            Ok(settings) => settings,
            Err(error) => {
                crate::diagnostics::notice(app, error);
                return None;
            }
        };
        let previous_tone_mapping = saved.hdr_tone_mapping.clone();
        let tone_mapping_changed = tone_mapping != previous_tone_mapping;
        let video_threads = match super::super::profile_window::video_threads(window) {
            Ok(threads) => threads,
            Err(message) => {
                window.set_video_threads_text(saved.video_threads.to_string().into());
                crate::diagnostics::notice(app, message);
                return None;
            }
        };
        let previous_video_threads = saved.video_threads;
        let video_threads_changed = video_threads != previous_video_threads;
        let force_dedicated_gpu = if window.get_force_dedicated_gpu_available() {
            use slint::ComponentHandle;
            window
                .global::<crate::VideoSettingsState>()
                .get_force_dedicated_gpu()
        } else {
            saved.force_dedicated_gpu
        };
        let controls = read_or_refresh(
            model.read_section::<control_preferences::Settings>(window),
            app,
            window,
        )?;
        let key_bindings = read_or_refresh(
            key_bindings::Settings::read_window(window).map_err(SectionError::into_message),
            app,
            window,
        )?;
        let advanced = read_or_refresh(
            advanced_preferences::Settings::read_window(window).map_err(SectionError::into_message),
            app,
            window,
        )?;
        let advanced_changed = advanced.needs_restart(&baseline.advanced);
        let audio_restart_required = audio.needs_restart(&baseline.audio);
        let proxy_restart_required = network.http_proxy != baseline.network.http_proxy;
        let audio_edits = audio.live_changes(&saved.audio);
        let previous_online_videos = read_or_refresh(
            crate::network_ytdl_preferences::current_player(app),
            app,
            window,
        )?;
        let online_videos =
            read_or_refresh(model.read_section::<OnlineVideos>(window), app, window)?;
        Some(Self {
            previous_cache,
            cache,
            network,
            audio,
            previous_audio: saved.audio.clone(),
            audio_edits,
            tone_mapping,
            previous_tone_mapping,
            tone_mapping_changed,
            video_threads,
            previous_video_threads,
            video_threads_changed,
            force_dedicated_gpu,
            force_dedicated_gpu_changed: force_dedicated_gpu != baseline.force_dedicated_gpu,
            controls,
            key_bindings,
            advanced,
            advanced_changed,
            audio_restart_required,
            proxy_restart_required,
            extractor_path_restart_required: online_videos.search_path
                != baseline.network_online_videos.search_path,
            previous_online_videos,
            online_videos,
        })
    }

    pub(super) fn committed_audio(&self, applied: &Applied) -> &[audio_preferences::LiveOption] {
        if applied.audio {
            &self.audio_edits
        } else {
            &[]
        }
    }

    pub(super) fn restart_notice(&self) -> Option<&'static str> {
        if self.advanced_changed {
            Some("Advanced settings apply after restarting Riina")
        } else if self.audio_restart_required {
            Some("Audio engine preferences apply after restarting Riina")
        } else if self.proxy_restart_required {
            Some("The HTTP proxy applies after restarting Riina")
        } else if self.extractor_path_restart_required {
            Some("The custom youtube-dl path applies after restarting Riina")
        } else if self.force_dedicated_gpu_changed {
            Some("The GPU preference applies after restarting Riina")
        } else {
            None
        }
    }

    pub(super) fn apply(
        &self,
        app: &PlayerWindow,
        sender: &CommandSender,
        general: &general::Draft,
        applied: &mut Applied,
    ) -> Result<(), String> {
        crate::network_cache_preferences::apply(sender, app, &self.previous_cache, &self.cache)?;
        crate::network_ytdl_preferences::apply(
            sender,
            app,
            &self.previous_online_videos,
            &self.online_videos,
        )?;
        if general.selected.flags.keep_open_on_file_end
            != general.previous.flags.keep_open_on_file_end
            || general.selected.flags.playlist_auto_play_next
                != general.previous.flags.playlist_auto_play_next
        {
            sender.send(Command::SetPlaybackEndPolicy {
                keep_open_on_file_end: general.selected.flags.keep_open_on_file_end,
                playlist_auto_play_next: general.selected.flags.playlist_auto_play_next,
            })?;
            applied.end_policy = true;
        }
        if self.tone_mapping_changed {
            sender.send(Command::SetToneMapping(self.tone_mapping.clone()))?;
            applied.tone_mapping = true;
        }
        if self.video_threads_changed {
            sender.send(Command::VideoThreads(self.video_threads))?;
            applied.video_threads = true;
        }
        if !self.audio_edits.is_empty() {
            sender.send(Command::SetAudioOptions(self.audio_edits.clone()))?;
            applied.audio = true;
        }
        Ok(())
    }

    pub(super) fn put(&self, preferences: &mut Preferences) {
        self.audio.clone().put(preferences);
        preferences.video_threads = self.video_threads;
        preferences.force_dedicated_gpu = self.force_dedicated_gpu;
        self.key_bindings.clone().put(preferences);
        self.tone_mapping.clone().put(preferences);
        self.network.clone().put(preferences);
        self.advanced.clone().put(preferences);
        self.online_videos.clone().put(preferences);
        self.cache.clone().put(preferences);
        self.controls.clone().put(preferences);
    }

    pub(super) fn restore(
        &self,
        app: &PlayerWindow,
        window: &PreferencesWindow,
        sender: &CommandSender,
        general: &general::Draft,
        applied: &Applied,
    ) {
        self.previous_audio.write_window(window);
        let previous = self.previous_audio.live_changes(&self.audio);
        if applied.audio {
            crate::preferences::restore_playback(sender, Command::SetAudioOptions(previous));
        }
        if applied.end_policy {
            crate::preferences::restore_playback(
                sender,
                Command::SetPlaybackEndPolicy {
                    keep_open_on_file_end: general.previous.flags.keep_open_on_file_end,
                    playlist_auto_play_next: general.previous.flags.playlist_auto_play_next,
                },
            );
        }
        if applied.video_threads {
            crate::preferences::restore_playback(
                sender,
                Command::VideoThreads(self.previous_video_threads),
            );
            window.set_video_threads_text(self.previous_video_threads.to_string().into());
        }
        if applied.tone_mapping {
            crate::preferences::restore_playback(
                sender,
                Command::SetToneMapping(self.previous_tone_mapping.clone()),
            );
        }
        crate::network_ytdl_preferences::restore(
            sender,
            app,
            &self.previous_online_videos,
            &self.online_videos,
        );
        crate::network_cache_preferences::restore(sender, app, &self.previous_cache, &self.cache);
    }
}
