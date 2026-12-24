//! Own the WinRT transport object, event registrations, and last published playback state.
use super::super::desktop_artwork::Artwork;
use super::{
    CommandSender, PlaybackStore, PlayerWindow, actions::Destination, events::Events,
    taskbar::Transport, thumbnail::Thumbnail,
};
use crate::platform::player_thumbnails::Samples;
use ::windows::{
    Foundation::TimeSpan,
    Media::{
        MediaPlaybackAutoRepeatMode, MediaPlaybackStatus, MediaPlaybackType,
        SystemMediaTransportControls as Controls, SystemMediaTransportControlsTimelineProperties,
    },
    Win32::{
        Foundation::HWND,
        System::WinRT::{
            ISystemMediaTransportControlsInterop, RO_INIT_SINGLETHREADED, RoInitialize,
            RoUninitialize,
        },
    },
    core::{HSTRING, factory},
};
use riina_core::{LoopMode, Phase, Playback, TrackKind, playlist::Direction};
use slint::Weak;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

struct Apartment;

impl Apartment {
    fn current_ui_thread() -> ::windows::core::Result<Self> {
        // SAFETY: this UI thread owns the native controls and presents a Win32 toplevel.
        unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: the registration keeps this object on the initializing UI thread.
        unsafe { RoUninitialize() };
    }
}

pub(super) struct Registration {
    controls: Controls,
    enabled: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    last: Option<Projection>,
    artwork: Artwork<Thumbnail>,
    destination: Destination,
    _events: Events,
    _apartment: Apartment,
}

impl Registration {
    pub(super) fn open(
        window: HWND,
        app: Weak<PlayerWindow>,
        latest: PlaybackStore,
        sender: CommandSender,
    ) -> ::windows::core::Result<Self> {
        let apartment = Apartment::current_ui_thread()?;
        let interop = factory::<Controls, ISystemMediaTransportControlsInterop>()?;
        // SAFETY: window is the live foreground-capable top-level Slint/Winit window on this UI thread.
        let controls = unsafe { interop.GetForWindow::<Controls>(window) }?;
        let enabled = Arc::new(AtomicBool::new(false));
        let generation = Arc::new(AtomicU64::new(0));
        let destination =
            Destination::new(app, latest, sender, enabled.clone(), generation.clone());
        let events = Events::open(&controls, destination.clone())?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsStopEnabled(true)?;
        Ok(Self {
            controls,
            enabled,
            generation,
            last: None,
            artwork: Artwork::default(),
            destination,
            _events: events,
            _apartment: apartment,
        })
    }

    pub(super) fn destination(&self) -> Destination {
        self.destination.clone()
    }

    pub(super) fn transport(&self) -> Option<Transport> {
        self.last.as_ref().map(|now| Transport {
            playing: now.status == MediaPlaybackStatus::Playing,
            next: now.next,
            previous: now.previous,
        })
    }

    pub(super) fn synchronize(
        &mut self,
        playback: &Playback,
        samples: Option<&Samples>,
        preview_enabled: bool,
    ) -> ::windows::core::Result<()> {
        let mut now = Projection::read(playback);
        now.media.artwork = self
            .artwork
            .synchronize(playback, samples, preview_enabled, Thumbnail::prepare)
            .cloned();
        let last = self.last.as_ref();
        if last.is_none_or(|last| last.media != now.media) {
            now.media.publish(&self.controls)?;
        }
        if last.is_none_or(|last| last.status != now.status) {
            self.controls.SetPlaybackStatus(now.status)?;
        }
        if last.is_none_or(|last| last.rate != now.rate) {
            self.controls.SetPlaybackRate(now.rate)?;
        }
        if last.is_none_or(|last| last.repeat != now.repeat) {
            self.controls.SetAutoRepeatMode(now.repeat)?;
        }
        if last.is_none_or(|last| (last.next, last.previous) != (now.next, now.previous)) {
            self.controls.SetIsNextEnabled(now.next)?;
            self.controls.SetIsPreviousEnabled(now.previous)?;
        }
        if last.is_none_or(|last| last.seekable != now.seekable) {
            self.controls.SetIsFastForwardEnabled(now.seekable)?;
            self.controls.SetIsRewindEnabled(now.seekable)?;
        }
        if last.is_none_or(|last| {
            last.media.generation != now.media.generation
                || (last.position, last.duration, last.seekable)
                    != (now.position, now.duration, now.seekable)
        }) {
            now.update_timeline(&self.controls)?;
        }
        self.generation
            .store(now.media.generation, Ordering::Release);
        if self.last.is_none() {
            self.controls.SetIsEnabled(true)?;
            self.enabled.store(true, Ordering::Release);
        }
        self.last = Some(now);
        Ok(())
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.enabled.store(false, Ordering::Release);
        // Best-effort during teardown; the object is released next either way.
        let _ = self.controls.SetIsEnabled(false);
        // Best-effort during teardown; the object is released next either way.
        let _ = self
            .controls
            .DisplayUpdater()
            .and_then(|updater| updater.ClearAll());
    }
}

#[derive(PartialEq)]
struct Metadata {
    generation: u64,
    title: String,
    artist: String,
    album: String,
    audio_only: bool,
    artwork: Option<Thumbnail>,
}

impl Metadata {
    fn publish(&self, controls: &Controls) -> ::windows::core::Result<()> {
        let updater = controls.DisplayUpdater()?;
        updater.ClearAll()?;
        let title = HSTRING::from(&self.title);
        if self.audio_only {
            updater.SetType(MediaPlaybackType::Music)?;
            let music = updater.MusicProperties()?;
            music.SetTitle(&title)?;
            music.SetArtist(&HSTRING::from(&self.artist))?;
            music.SetAlbumTitle(&HSTRING::from(&self.album))?;
        } else {
            updater.SetType(MediaPlaybackType::Video)?;
            updater.VideoProperties()?.SetTitle(&title)?;
        }
        if let Some(artwork) = &self.artwork
            && let Err(error) = artwork
                .reference()
                .and_then(|stream| updater.SetThumbnail(&stream))
        {
            crate::diagnostics::warn!("Could not update Windows media artwork: {error}");
        }
        updater.Update()
    }
}

struct Projection {
    media: Metadata,
    status: MediaPlaybackStatus,
    rate: f64,
    repeat: MediaPlaybackAutoRepeatMode,
    next: bool,
    previous: bool,
    seekable: bool,
    position: i64,
    duration: i64,
}

impl Projection {
    fn read(playback: &Playback) -> Self {
        let current = playback.playlist.current_index();
        let count = playback.playlist.len();
        let repeat = playback.loop_playlist.as_deref();
        let position = ticks(playback.position);
        let duration = ticks(playback.duration).max(position);
        let audio_only = !playback
            .tracks
            .iter()
            .any(|track| track.kind == TrackKind::Video && !track.albumart);
        let metadata = if audio_only {
            playback.music_metadata()
        } else {
            playback.file_metadata()
        };
        Self {
            media: Metadata {
                generation: playback.generation,
                title: metadata.title.to_owned(),
                artist: metadata.artist.unwrap_or_default().to_owned(),
                album: metadata.album.unwrap_or_default().to_owned(),
                audio_only,
                artwork: None,
            },
            status: if matches!(
                playback.phase,
                Phase::Ended | Phase::Stopped | Phase::Failed
            ) {
                MediaPlaybackStatus::Stopped
            } else if playback.paused {
                MediaPlaybackStatus::Paused
            } else if matches!(playback.phase, Phase::Loading | Phase::Buffering) {
                MediaPlaybackStatus::Changing
            } else {
                MediaPlaybackStatus::Playing
            },
            rate: if playback.speed.is_finite() && playback.speed >= 0.01 {
                playback.speed
            } else {
                1.0
            },
            repeat: match playback.loop_mode() {
                LoopMode::Off => MediaPlaybackAutoRepeatMode::None,
                LoopMode::File => MediaPlaybackAutoRepeatMode::Track,
                LoopMode::Playlist => MediaPlaybackAutoRepeatMode::List,
            },
            next: Direction::Next.available(current, count, repeat),
            previous: Direction::Previous.available(current, count, repeat),
            seekable: playback.seekable,
            position,
            duration,
        }
    }

    fn update_timeline(&self, controls: &Controls) -> ::windows::core::Result<()> {
        let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
        timeline.SetEndTime(TimeSpan {
            Duration: self.duration,
        })?;
        timeline.SetPosition(TimeSpan {
            Duration: self.position,
        })?;
        timeline.SetMaxSeekTime(TimeSpan {
            Duration: if self.seekable { self.duration } else { 0 },
        })?;
        controls.UpdateTimelineProperties(&timeline)
    }
}

fn ticks(seconds: Option<f64>) -> i64 {
    (seconds
        .filter(|value| value.is_finite())
        .unwrap_or_default()
        .max(0.0)
        * 10_000_000.0) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the native Windows system media service and an isolated desktop"]
    fn owned_registration_publishes_and_clears_native_metadata() {
        use crate::platform::system_media_session::desktop_artwork::playback_with_external_cover;
        use ::windows::{
            Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_OVERLAPPEDWINDOW},
            core::w,
        };
        use std::{
            thread,
            time::{Duration, Instant},
        };

        struct TestWindow(HWND);
        impl Drop for TestWindow {
            fn drop(&mut self) {
                // SAFETY: this test created the window on the current thread.
                let _ = unsafe { DestroyWindow(self.0) };
            }
        }

        let _apartment = Apartment::current_ui_thread().unwrap();
        // SAFETY: STATIC is a predefined class and each optional pointer is absent.
        let window = TestWindow(
            unsafe {
                CreateWindowExW(
                    Default::default(),
                    w!("STATIC"),
                    w!("Riina media test"),
                    WS_OVERLAPPEDWINDOW,
                    0,
                    0,
                    320,
                    180,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .unwrap(),
        );
        let (sender, _engine) = CommandSender::recording(4);
        let mut registration =
            Registration::open(window.0, Weak::default(), PlaybackStore::default(), sender)
                .unwrap();
        let mut playback = Playback {
            generation: 17,
            title: "Riina native isolated fixture".into(),
            seekable: true,
            position: Some(0.5),
            duration: Some(5.0),
            speed: 1.5,
            loop_file: Some("inf".into()),
            ..playback_with_external_cover()
        };
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            registration.synchronize(&playback, None, false).unwrap();
            if registration
                .last
                .as_ref()
                .is_some_and(|last| last.media.artwork.is_some())
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "cover worker did not prepare a thumbnail"
            );
            thread::sleep(Duration::from_millis(10));
        }
        let controls = registration.controls.clone();
        let display = controls.DisplayUpdater().unwrap();
        assert!(controls.IsEnabled().unwrap());
        assert_eq!(
            controls.PlaybackStatus().unwrap(),
            MediaPlaybackStatus::Paused
        );
        assert_eq!(
            display
                .MusicProperties()
                .unwrap()
                .Title()
                .unwrap()
                .to_string_lossy(),
            playback.title,
        );
        assert!(display.Thumbnail().is_ok());
        assert_eq!(controls.PlaybackRate().unwrap(), 1.5);
        assert_eq!(
            controls.AutoRepeatMode().unwrap(),
            MediaPlaybackAutoRepeatMode::Track
        );

        playback.generation += 1;
        playback.tracks = Default::default();
        playback.speed = 0.75;
        playback.loop_file = Some("no".into());
        playback.loop_playlist = Some("inf".into());
        registration.synchronize(&playback, None, false).unwrap();
        assert!(display.Thumbnail().is_err());
        assert_eq!(controls.PlaybackRate().unwrap(), 0.75);
        assert_eq!(
            controls.AutoRepeatMode().unwrap(),
            MediaPlaybackAutoRepeatMode::List
        );

        playback.speed = f64::NAN;
        playback.loop_playlist = Some("no".into());
        registration.synchronize(&playback, None, false).unwrap();
        assert_eq!(controls.PlaybackRate().unwrap(), 1.0);
        assert_eq!(
            controls.AutoRepeatMode().unwrap(),
            MediaPlaybackAutoRepeatMode::None
        );

        drop(registration);
        assert!(!controls.IsEnabled().unwrap());
        assert_eq!(
            controls.DisplayUpdater().unwrap().Type().unwrap(),
            MediaPlaybackType::Unknown
        );
    }

    #[test]
    fn shell_projection_reports_pause_and_end_with_nonnegative_timeline() {
        let mut playback = Playback {
            generation: 3,
            title: "Fixture".into(),
            phase: Phase::Paused,
            paused: true,
            seekable: true,
            position: Some(2.5),
            duration: Some(5.0),
            ..Playback::default()
        };
        let paused = Projection::read(&playback);
        assert_eq!(paused.status, MediaPlaybackStatus::Paused);
        assert_eq!(paused.position, 25_000_000);
        assert_eq!(paused.duration, 50_000_000);
        assert_eq!(paused.media.generation, 3);

        playback.phase = Phase::Ended;
        playback.paused = false;
        playback.position = Some(-1.0);
        playback.duration = Some(f64::NAN);
        let ended = Projection::read(&playback);
        assert_eq!(ended.status, MediaPlaybackStatus::Stopped);
        assert_eq!((ended.position, ended.duration), (0, 0));
    }

    #[test]
    fn shell_playlist_buttons_follow_remaining_playlist_repeat() {
        let mut playback = Playback {
            phase: Phase::Paused,
            playlist: vec![
                riina_core::PlaylistEntry {
                    id: 1,
                    filename: "first.mkv".into(),
                    title: None,
                    current: true,
                    playing: true,
                },
                riina_core::PlaylistEntry {
                    id: 2,
                    filename: "next.mkv".into(),
                    title: None,
                    current: false,
                    playing: false,
                },
            ]
            .into(),
            ..Playback::default()
        };
        for (repeat, allows_previous) in [("no", false), ("1", false), ("2", true), ("inf", true)] {
            playback.loop_playlist = Some(repeat.into());
            let projection = Projection::read(&playback);
            assert!(projection.next);
            assert_eq!(projection.previous, allows_previous);
        }
    }
}
