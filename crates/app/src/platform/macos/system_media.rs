mod artwork;
mod commands;

use crate::platform::system_media_session::{
    artwork::{CoverSource, cover_sources, timeline_artwork_position},
    key_actions::Transport,
    ownership::PlaybackTarget,
    remote_profile::{Profile, Refresh, Update},
};
use crate::thumbnail_preview::Controller as ThumbnailCache;
use artwork::Artwork;
use block2::RcBlock;
use commands::Commands;
use objc2::{
    rc::Retained,
    runtime::{NSObject, ProtocolObject},
};
use objc2_app_kit::{
    NSApplicationDidBecomeActiveNotification, NSApplicationDidResignActiveNotification,
    NSWorkspace, NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{
    NSDictionary, NSNotificationCenter, NSNumber, NSObjectProtocol, NSOperationQueue, NSString,
    NSURL,
};
use objc2_media_player::{
    MPMediaItemPropertyAlbumTitle, MPMediaItemPropertyArtist, MPMediaItemPropertyArtwork,
    MPMediaItemPropertyPlaybackDuration, MPMediaItemPropertyTitle, MPNowPlayingInfoCenter,
    MPNowPlayingInfoMediaType, MPNowPlayingInfoPropertyAssetURL,
    MPNowPlayingInfoPropertyChapterCount, MPNowPlayingInfoPropertyChapterNumber,
    MPNowPlayingInfoPropertyDefaultPlaybackRate, MPNowPlayingInfoPropertyElapsedPlaybackTime,
    MPNowPlayingInfoPropertyMediaType, MPNowPlayingInfoPropertyPlaybackQueueCount,
    MPNowPlayingInfoPropertyPlaybackQueueIndex, MPNowPlayingInfoPropertyPlaybackRate,
    MPNowPlayingPlaybackState, MPRemoteCommandCenter, MPRepeatType,
};
use riina_core::{LoopMode, Phase, Playback, sync::lock};
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    time::Instant,
};

#[derive(Clone, Debug)]
pub(crate) enum RemoteMediaAction {
    Transport(Transport),
    Next,
    Previous,
    Forward(f64),
    Backward(f64),
    Position(f64),
    Rate(f32),
    Repeat,
}

#[derive(Clone, Copy)]
pub(in crate::platform) enum SystemActivity {
    Sleep,
    Inactive,
    Active,
}

pub(in crate::platform) enum MediaEvent {
    Remote {
        target: PlaybackTarget,
        action: RemoteMediaAction,
        registration: Arc<()>,
    },
    Activity(SystemActivity),
}

#[derive(Clone)]
struct RemoteQueue {
    sender: SyncSender<MediaEvent>,
    target: Arc<Mutex<Option<PlaybackTarget>>>,
    delivery: crate::background::CoalescedUiCallback,
}

impl RemoteQueue {
    fn current_target(&self) -> Option<PlaybackTarget> {
        *lock(&self.target)
    }

    fn send(&self, event: MediaEvent) -> bool {
        match self.sender.try_send(event) {
            Ok(()) => {
                self.delivery
                    .post(|| crate::platform::system_media_session::wake_application);
                true
            }
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => false,
        }
    }
}

pub(crate) struct SystemMediaControls {
    center: Retained<MPRemoteCommandCenter>,
    queue: RemoteQueue,
    receiver: Receiver<MediaEvent>,
    commands: Option<Commands>,
    now_playing: Retained<MPNowPlayingInfoCenter>,
    _lifecycle_observers: [LifecycleObserver; 3],
    last_published: Option<NowPlayingSnapshot>,
    artwork: Artwork,
    refresh: Refresh,
}

struct LifecycleObserver {
    center: Retained<NSNotificationCenter>,
    token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl Drop for LifecycleObserver {
    fn drop(&mut self) {
        // SAFETY: this observer is removed from its own center on the UI thread.
        unsafe { self.center.removeObserver(self.token.as_ref()) };
    }
}

fn subscribe_to_activity(queue: &RemoteQueue) -> [LifecycleObserver; 3] {
    let application = NSNotificationCenter::defaultCenter();
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: the notification names are immutable AppKit constants.
    let registrations = unsafe {
        [
            (
                workspace,
                NSWorkspaceWillSleepNotification,
                SystemActivity::Sleep,
            ),
            (
                application.clone(),
                NSApplicationDidResignActiveNotification,
                SystemActivity::Inactive,
            ),
            (
                application,
                NSApplicationDidBecomeActiveNotification,
                SystemActivity::Active,
            ),
        ]
    };
    registrations.map(|(center, name, activity)| {
        let queue = queue.clone();
        let handler = RcBlock::new(move |_| {
            queue.send(MediaEvent::Activity(activity));
        });
        // SAFETY: the center copies the block, which only queues owned events.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(name),
                None,
                Some(&NSOperationQueue::mainQueue()),
                &handler,
            )
        };
        LifecycleObserver { center, token }
    })
}

#[derive(PartialEq)]
struct NowPlayingSnapshot {
    generation: u64,
    title: String,
    artist: Option<String>,
    album: Option<String>,
    duration: Option<f64>,
    position: Option<f64>,
    speed: f64,
    paused: bool,
    phase: Phase,
    loop_mode: LoopMode,
    audio_media: bool,
    queue_count: usize,
    queue_index: Option<usize>,
    chapter_count: usize,
    chapter_index: Option<usize>,
    artwork_enabled: bool,
    asset_url: Option<String>,
    covers: Vec<CoverSource>,
    timeline_position: Option<f64>,
}

impl NowPlayingSnapshot {
    fn from_playback(state: &Playback, thumbnail_preview_enabled: bool) -> Self {
        let audio_status = state.audio_status();
        let audio_media = audio_status == riina_core::music_mode::AudioStatus::Audio;
        let metadata = if audio_media {
            state.music_metadata()
        } else {
            state.file_metadata()
        };
        let artwork_enabled = artwork::is_enabled();
        let covers = if artwork_enabled {
            cover_sources(state).collect()
        } else {
            Vec::new()
        };
        let asset_url = state.playlist.current().map(|entry| entry.filename.clone());
        let local_asset = asset_url
            .as_deref()
            .is_some_and(|url| !riina_core::media_reference::is_network_url_candidate(url));
        Self {
            generation: state.generation,
            title: metadata.title.to_owned(),
            artist: metadata.artist.filter(|_| audio_media).map(str::to_owned),
            album: metadata.album.filter(|_| audio_media).map(str::to_owned),
            duration: state
                .duration
                .filter(|value| value.is_finite() && *value >= 0.0),
            position: state
                .position
                .filter(|value| value.is_finite() && *value >= 0.0),
            speed: if state.speed.is_finite() {
                state.speed
            } else {
                1.0
            },
            paused: state.paused || state.phase != Phase::Playing,
            phase: state.phase,
            loop_mode: state.loop_mode(),
            audio_media,
            queue_count: state.playlist.len(),
            queue_index: state.playlist.current_index(),
            chapter_count: state.chapters.len(),
            chapter_index: state.current_chapter_index(),
            artwork_enabled,
            asset_url,
            covers,
            timeline_position: timeline_artwork_position(
                state,
                artwork_enabled && thumbnail_preview_enabled && local_asset,
            ),
        }
    }
}

impl SystemMediaControls {
    pub(crate) fn new(library: PathBuf) -> Self {
        let (sender, receiver) = mpsc::sync_channel(64);
        // SAFETY: construction and all subsequent MediaPlayer access stay on
        // the macOS UI thread that owns this controller.
        let center = unsafe { MPRemoteCommandCenter::sharedCommandCenter() };
        // SAFETY: the default MediaPlayer info center is process-global and is
        // accessed on the same UI thread as its remote command center.
        let now_playing = unsafe { MPNowPlayingInfoCenter::defaultCenter() };
        let queue = RemoteQueue {
            sender,
            target: Arc::default(),
            delivery: Default::default(),
        };
        let lifecycle_observers = subscribe_to_activity(&queue);
        Self {
            center,
            queue,
            receiver,
            commands: None,
            now_playing,
            _lifecycle_observers: lifecycle_observers,
            last_published: None,
            artwork: Artwork::new(library),
            refresh: Refresh::default(),
        }
    }

    pub(crate) fn switch_player(&mut self, samples: Option<&Rc<RefCell<ThumbnailCache>>>) {
        self.set_remote_target(None);
        if self.last_published.take().is_some() {
            self.clear_now_playing();
        }
        self.artwork.switch_timeline(samples);
    }

    pub(in crate::platform) fn set_remote_target(&self, target: Option<PlaybackTarget>) {
        *lock(&self.queue.target) = target.filter(|_| self.commands.is_some());
    }

    pub(in crate::platform) fn synchronize(&mut self, profile: Option<Rc<Profile>>) {
        match self.refresh.update(profile, Instant::now()) {
            Update::Keep => {}
            Update::Retire => self.retire_commands(),
            Update::Disable => {
                self.retire_commands();
                self.last_published = None;
                self.clear_now_playing();
            }
            Update::Install(intervals) => {
                self.commands = Some(Commands::install(
                    &self.center,
                    self.queue.clone(),
                    intervals,
                ));
            }
        }
    }

    fn retire_commands(&mut self) {
        self.set_remote_target(None);
        self.commands.take();
    }

    pub(crate) fn publish_playback(&mut self, state: &Playback, thumbnail_preview_enabled: bool) {
        let active = !matches!(state.phase, Phase::Stopped | Phase::Loading | Phase::Failed);
        if !active {
            if self.last_published.take().is_some() {
                self.clear_now_playing();
            }
            return;
        }

        let snapshot = NowPlayingSnapshot::from_playback(state, thumbnail_preview_enabled);
        let artwork_changed = self
            .artwork
            .synchronize(self.last_published.as_ref(), &snapshot);
        let position_changed = self.last_published.as_ref().is_some_and(|previous| {
            match (previous.position, snapshot.position) {
                (Some(old), Some(new)) => (new - old).abs() >= 1.0,
                (old, new) => old != new,
            }
        });
        let metadata_changed = self.last_published.as_ref().is_none_or(|previous| {
            previous.generation != snapshot.generation
                || previous.title != snapshot.title
                || previous.artist != snapshot.artist
                || previous.album != snapshot.album
                || previous.duration != snapshot.duration
                || previous.speed != snapshot.speed
                || previous.paused != snapshot.paused
                || previous.phase != snapshot.phase
                || previous.loop_mode != snapshot.loop_mode
                || previous.audio_media != snapshot.audio_media
                || previous.queue_count != snapshot.queue_count
                || previous.queue_index != snapshot.queue_index
                || previous.chapter_count != snapshot.chapter_count
                || previous.chapter_index != snapshot.chapter_index
        });
        if metadata_changed || position_changed || artwork_changed {
            self.write_now_playing(&snapshot);
            self.last_published = Some(snapshot);
        }
    }

    fn write_now_playing(&self, state: &NowPlayingSnapshot) {
        // SAFETY: MediaPlayer exports immutable NSString keys for its public
        // metadata dictionary, and this is called only on the UI thread.
        let (keys, values) = unsafe {
            let mut keys = vec![MPMediaItemPropertyTitle];
            let mut values = vec![NSString::from_str(&state.title).into_super()];
            if let Some(artist) = &state.artist {
                keys.push(MPMediaItemPropertyArtist);
                values.push(NSString::from_str(artist).into_super());
            }
            if let Some(album) = &state.album {
                keys.push(MPMediaItemPropertyAlbumTitle);
                values.push(NSString::from_str(album).into_super());
            }
            if let Some(asset_url) = state.asset_url.as_deref().and_then(now_playing_asset_url) {
                keys.push(MPNowPlayingInfoPropertyAssetURL);
                values.push(asset_url.into_super());
            }
            if let Some(artwork) = self.artwork.current() {
                keys.push(MPMediaItemPropertyArtwork);
                values.push(artwork.clone().into_super());
            }
            if let Some(duration) = state.duration {
                keys.push(MPMediaItemPropertyPlaybackDuration);
                values.push(NSNumber::new_f64(duration).into_super().into_super());
            }
            keys.extend([
                MPNowPlayingInfoPropertyMediaType,
                MPNowPlayingInfoPropertyPlaybackQueueCount,
            ]);
            values.extend([
                NSNumber::new_i64(if state.audio_media {
                    MPNowPlayingInfoMediaType::Audio.0 as i64
                } else {
                    MPNowPlayingInfoMediaType::Video.0 as i64
                })
                .into_super()
                .into_super(),
                NSNumber::new_usize(state.queue_count)
                    .into_super()
                    .into_super(),
            ]);
            if let Some(index) = state.queue_index {
                keys.push(MPNowPlayingInfoPropertyPlaybackQueueIndex);
                values.push(NSNumber::new_usize(index).into_super().into_super());
            }
            if state.chapter_count > 0 {
                keys.push(MPNowPlayingInfoPropertyChapterCount);
                values.push(
                    NSNumber::new_usize(state.chapter_count)
                        .into_super()
                        .into_super(),
                );
                if let Some(index) = state.chapter_index {
                    keys.push(MPNowPlayingInfoPropertyChapterNumber);
                    values.push(NSNumber::new_usize(index).into_super().into_super());
                }
            }
            keys.extend([
                MPNowPlayingInfoPropertyElapsedPlaybackTime,
                MPNowPlayingInfoPropertyPlaybackRate,
                MPNowPlayingInfoPropertyDefaultPlaybackRate,
            ]);
            values.extend([
                NSNumber::new_f64(state.position.unwrap_or_default())
                    .into_super()
                    .into_super(),
                NSNumber::new_f64(if state.paused { 0.0 } else { state.speed })
                    .into_super()
                    .into_super(),
                NSNumber::new_f64(1.0).into_super().into_super(),
            ]);
            (keys, values)
        };
        let info: Retained<NSDictionary<NSString, NSObject>> =
            NSDictionary::from_retained_objects(&keys, &values);
        // SAFETY: its NSString, NSNumber, and NSURL values are all NSObjects and
        // therefore valid as AnyObject values.
        let info = unsafe { info.cast_unchecked::<NSString, objc2::runtime::AnyObject>() };
        // SAFETY: MediaPlayer copies this immutable dictionary on the UI thread.
        unsafe { self.now_playing.setNowPlayingInfo(Some(info)) };
        // SAFETY: playback state is owned by this app and updated on its UI thread.
        unsafe {
            self.now_playing.setPlaybackState(if state.paused {
                MPNowPlayingPlaybackState::Paused
            } else {
                MPNowPlayingPlaybackState::Playing
            });
        }
        // SAFETY: the command center is retained and accessed on the main UI thread.
        let repeat_command = unsafe { self.center.changeRepeatModeCommand() };
        let repeat_type = match state.loop_mode {
            LoopMode::Off => MPRepeatType::Off,
            LoopMode::File => MPRepeatType::One,
            LoopMode::Playlist => MPRepeatType::All,
        };
        // SAFETY: current repeat state mirrors the app's observed loop mode.
        unsafe { repeat_command.setCurrentRepeatType(repeat_type) };
    }

    fn clear_now_playing(&mut self) {
        self.artwork.clear();
        // SAFETY: this app owns the info-center entry while media controls are active.
        unsafe {
            self.now_playing.setNowPlayingInfo(None);
            self.now_playing
                .setPlaybackState(MPNowPlayingPlaybackState::Stopped);
        }
    }

    pub(in crate::platform) fn drain_events(&self) -> impl Iterator<Item = MediaEvent> + '_ {
        self.receiver.try_iter().filter(|event| match event {
            MediaEvent::Remote { registration, .. } => self
                .commands
                .as_ref()
                .is_some_and(|commands| commands.accepts(registration)),
            MediaEvent::Activity(_) => true,
        })
    }
}

fn now_playing_asset_url(value: &str) -> Option<Retained<NSURL>> {
    if riina_core::media_reference::is_network_url_candidate(value) || value.starts_with("file://")
    {
        NSURL::URLWithString(&NSString::from_str(value))
    } else {
        Some(NSURL::fileURLWithPath(&NSString::from_str(value)))
    }
}

impl Drop for SystemMediaControls {
    fn drop(&mut self) {
        self.retire_commands();
        self.clear_now_playing();
    }
}
