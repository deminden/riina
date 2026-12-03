mod artwork;

use crate::platform::system_media_session::ownership::PlaybackTarget;
use crate::thumbnail_preview::Controller as ThumbnailCache;
use artwork::Artwork;
use block2::RcBlock;
use objc2::{
    rc::Retained,
    runtime::{AnyObject, NSObject, ProtocolObject},
};
use objc2_app_kit::{
    NSApplicationDidBecomeActiveNotification, NSApplicationDidResignActiveNotification,
    NSWorkspace, NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSNotificationCenter, NSNumber, NSObjectProtocol, NSOperationQueue,
    NSString, NSURL,
};
use objc2_media_player::{
    MPChangePlaybackPositionCommandEvent, MPChangePlaybackRateCommandEvent,
    MPChangeRepeatModeCommandEvent, MPMediaItemPropertyAlbumTitle, MPMediaItemPropertyArtist,
    MPMediaItemPropertyArtwork, MPMediaItemPropertyPlaybackDuration, MPMediaItemPropertyTitle,
    MPNowPlayingInfoCenter, MPNowPlayingInfoMediaType, MPNowPlayingInfoPropertyAssetURL,
    MPNowPlayingInfoPropertyChapterCount, MPNowPlayingInfoPropertyChapterNumber,
    MPNowPlayingInfoPropertyDefaultPlaybackRate, MPNowPlayingInfoPropertyElapsedPlaybackTime,
    MPNowPlayingInfoPropertyMediaType, MPNowPlayingInfoPropertyPlaybackQueueCount,
    MPNowPlayingInfoPropertyPlaybackQueueIndex, MPNowPlayingInfoPropertyPlaybackRate,
    MPNowPlayingPlaybackState, MPRemoteCommand, MPRemoteCommandCenter, MPRemoteCommandEvent,
    MPRemoteCommandHandlerStatus, MPRepeatType, MPSkipIntervalCommandEvent,
};
use riina_core::{LoopMode, Phase, Playback, sync::lock};
use std::{
    cell::RefCell,
    path::PathBuf,
    ptr::NonNull,
    rc::Rc,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub(crate) enum RemoteMediaAction {
    Play,
    Pause,
    Toggle,
    Stop,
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
    Remote(PlaybackTarget, RemoteMediaAction),
    Activity(SystemActivity),
}

#[derive(Clone)]
struct RemoteQueue {
    sender: SyncSender<MediaEvent>,
    target: Arc<Mutex<Option<PlaybackTarget>>>,
    delivery: crate::background::CoalescedUiCallback,
}

impl RemoteQueue {
    fn enqueue(&self, action: RemoteMediaAction) -> MPRemoteCommandHandlerStatus {
        let Some(target) = *lock(&self.target) else {
            return MPRemoteCommandHandlerStatus::NoActionableNowPlayingItem;
        };
        if self.send(MediaEvent::Remote(target, action)) {
            MPRemoteCommandHandlerStatus::Success
        } else {
            MPRemoteCommandHandlerStatus::CommandFailed
        }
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

type HandlerBlock = dyn Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus;

struct RegisteredTarget {
    command: Retained<MPRemoteCommand>,
    target: Retained<AnyObject>,
}

pub(crate) struct SystemMediaControls {
    center: Retained<MPRemoteCommandCenter>,
    queue: RemoteQueue,
    receiver: Receiver<MediaEvent>,
    targets: Vec<RegisteredTarget>,
    now_playing: Retained<MPNowPlayingInfoCenter>,
    _lifecycle_observers: [LifecycleObserver; 3],
    last_published: Option<NowPlayingSnapshot>,
    artwork: Artwork,
    configuration: Option<(String, Option<f64>, Option<f64>)>,
    pending_install_at: Option<Instant>,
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
    artwork_path: Option<String>,
    embedded_artwork_track: Option<i64>,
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
        let album_art_track = if artwork_enabled {
            state
                .tracks
                .iter()
                .find(|track| track.kind == riina_core::TrackKind::Video && track.albumart)
        } else {
            None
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
            artwork_path: album_art_track.and_then(|track| track.external_filename.clone()),
            embedded_artwork_track: album_art_track
                .filter(|track| track.external_filename.is_none())
                .map(|track| track.id),
            timeline_position: if artwork_enabled
                && thumbnail_preview_enabled
                && local_asset
                && audio_status == riina_core::music_mode::AudioStatus::Video
            {
                state
                    .duration
                    .filter(|duration| duration.is_finite() && *duration > 0.0)
                    .map(|duration| (duration / 2.0).min(60.0))
            } else {
                None
            },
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
            targets: Vec::new(),
            now_playing,
            _lifecycle_observers: lifecycle_observers,
            last_published: None,
            artwork: Artwork::new(library),
            configuration: None,
            pending_install_at: None,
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
        *lock(&self.queue.target) = target;
    }

    pub(crate) fn synchronize(
        &mut self,
        active: bool,
        profile: &str,
        forward_interval: Option<f64>,
        backward_interval: Option<f64>,
    ) {
        let requested = active.then(|| (profile.to_owned(), forward_interval, backward_interval));
        if self.configuration == requested {
            if self
                .pending_install_at
                .is_some_and(|deadline| Instant::now() >= deadline)
            {
                self.pending_install_at = None;
                if let Some((_, forward_interval, backward_interval)) = requested {
                    self.install_targets(forward_interval, backward_interval);
                }
            }
            return;
        }
        let delay_reinstall = self.configuration.is_some() && requested.is_some();
        self.remove_targets();
        self.configuration = requested.clone();
        let Some((_, forward_interval, backward_interval)) = requested else {
            self.pending_install_at = None;
            self.last_published = None;
            self.clear_now_playing();
            return;
        };
        if delay_reinstall {
            self.pending_install_at = Some(Instant::now() + Duration::from_secs(1));
            return;
        }
        self.install_targets(forward_interval, backward_interval);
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
        self.receiver.try_iter()
    }

    fn install_targets(&mut self, forward_interval: Option<f64>, backward_interval: Option<f64>) {
        // SAFETY: MPRemoteCommandCenter objects are accessed only from the
        // main UI thread; the handler blocks enqueue owned actions and never
        // call into AppKit from MediaPlayer's callback.
        unsafe {
            self.add_simple(self.center.playCommand(), RemoteMediaAction::Play);
            self.add_simple(self.center.pauseCommand(), RemoteMediaAction::Pause);
            self.add_simple(
                self.center.togglePlayPauseCommand(),
                RemoteMediaAction::Toggle,
            );
            self.add_simple(self.center.stopCommand(), RemoteMediaAction::Stop);
            self.add_simple(self.center.nextTrackCommand(), RemoteMediaAction::Next);
            self.add_simple(
                self.center.previousTrackCommand(),
                RemoteMediaAction::Previous,
            );
            let repeat = self.center.changeRepeatModeCommand();
            let sender = self.queue.clone();
            self.add_handler(repeat.into_super(), repeat_handler(sender));

            let forward = self.center.skipForwardCommand();
            self.set_interval(&forward, forward_interval);
            let sender = self.queue.clone();
            self.add_handler(forward.into_super(), skip_handler(sender, true));

            let backward = self.center.skipBackwardCommand();
            self.set_interval(&backward, backward_interval);
            let sender = self.queue.clone();
            self.add_handler(backward.into_super(), skip_handler(sender, false));

            let position = self.center.changePlaybackPositionCommand();
            let sender = self.queue.clone();
            self.add_handler(position.into_super(), position_handler(sender));

            let rate = self.center.changePlaybackRateCommand();
            let supported = [
                NSNumber::new_f64(0.5),
                NSNumber::new_f64(1.0),
                NSNumber::new_f64(1.5),
                NSNumber::new_f64(2.0),
            ];
            let rates = NSArray::from_retained_slice(&supported);
            rate.setSupportedPlaybackRates(&rates);
            let sender = self.queue.clone();
            self.add_handler(rate.into_super(), rate_handler(sender));
        }
    }

    unsafe fn add_simple(&mut self, command: Retained<MPRemoteCommand>, action: RemoteMediaAction) {
        let sender = self.queue.clone();
        // SAFETY: the caller owns the command on the UI thread and the handler only queues actions.
        unsafe { self.add_handler(command, move |_| sender.enqueue(action.clone())) };
    }

    unsafe fn add_handler(
        &mut self,
        command: Retained<MPRemoteCommand>,
        handler: impl Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus + 'static,
    ) {
        let block: RcBlock<HandlerBlock> = RcBlock::new(handler);
        // SAFETY: the UI thread retains the command and MediaPlayer copies the callback block.
        let target = unsafe { command.addTargetWithHandler(&block) };
        // SAFETY: the target is registered on the same live command on the UI thread.
        unsafe { command.setEnabled(true) };
        self.targets.push(RegisteredTarget { command, target });
    }

    unsafe fn set_interval(
        &self,
        command: &objc2_media_player::MPSkipIntervalCommand,
        interval: Option<f64>,
    ) {
        let interval = interval
            .filter(|value| value.is_finite() && *value > 0.0)
            .map(NSNumber::new_f64);
        let values = match interval {
            Some(interval) => NSArray::from_retained_slice(&[interval]),
            None => NSArray::<NSNumber>::from_slice(&[]),
        };
        // SAFETY: the retained array contains only valid positive interval numbers.
        unsafe { command.setPreferredIntervals(&values) };
    }

    fn remove_targets(&mut self) {
        for target in self.targets.drain(..) {
            // SAFETY: each token is returned by addTargetWithHandler and is
            // retained until it is removed from the same command object.
            unsafe {
                target.command.removeTarget(Some(&target.target));
            }
        }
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
        self.remove_targets();
        self.clear_now_playing();
    }
}

fn repeat_handler(
    sender: RemoteQueue,
) -> impl Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus + 'static {
    move |event| {
        // SAFETY: MediaPlayer passes a live command-event object for this callback.
        let event = unsafe { event.as_ref() };
        if event
            .downcast_ref::<MPChangeRepeatModeCommandEvent>()
            .is_none()
        {
            return MPRemoteCommandHandlerStatus::CommandFailed;
        }
        sender.enqueue(RemoteMediaAction::Repeat)
    }
}

fn skip_handler(
    sender: RemoteQueue,
    forward: bool,
) -> impl Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus + 'static {
    move |event| {
        // SAFETY: MediaPlayer passes a live command-event object for this callback.
        let event = unsafe { event.as_ref() };
        let Some(event) = event.downcast_ref::<MPSkipIntervalCommandEvent>() else {
            return MPRemoteCommandHandlerStatus::CommandFailed;
        };
        // SAFETY: the typed event was checked immediately above.
        let interval = unsafe { event.interval() };
        sender.enqueue(if forward {
            RemoteMediaAction::Forward(interval)
        } else {
            RemoteMediaAction::Backward(interval)
        })
    }
}

fn position_handler(
    sender: RemoteQueue,
) -> impl Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus + 'static {
    move |event| {
        // SAFETY: MediaPlayer passes a live command-event object for this callback.
        let event = unsafe { event.as_ref() };
        let Some(event) = event.downcast_ref::<MPChangePlaybackPositionCommandEvent>() else {
            return MPRemoteCommandHandlerStatus::CommandFailed;
        };
        // SAFETY: the typed event was checked immediately above.
        let position = unsafe { event.positionTime() };
        sender.enqueue(RemoteMediaAction::Position(position))
    }
}

fn rate_handler(
    sender: RemoteQueue,
) -> impl Fn(NonNull<MPRemoteCommandEvent>) -> MPRemoteCommandHandlerStatus + 'static {
    move |event| {
        // SAFETY: MediaPlayer passes a live command-event object for this callback.
        let event = unsafe { event.as_ref() };
        let Some(event) = event.downcast_ref::<MPChangePlaybackRateCommandEvent>() else {
            return MPRemoteCommandHandlerStatus::CommandFailed;
        };
        // SAFETY: the typed event was checked immediately above.
        let rate = unsafe { event.playbackRate() };
        sender.enqueue(RemoteMediaAction::Rate(rate))
    }
}
