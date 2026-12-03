//! Prepare desktop artwork for the current playback generation.

use super::artwork::capture_video_artwork;
use crate::{file_actions::local_media_path, platform::player_thumbnails::Samples};
use riina_core::{Playback, TrackKind, music_mode::AudioStatus};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
};

pub(super) struct Artwork<T> {
    request: Option<Request>,
    task: Option<Task<T>>,
    prepared: Option<T>,
    tried_timeline: bool,
}

impl<T> Default for Artwork<T> {
    fn default() -> Self {
        Self {
            request: None,
            task: None,
            prepared: None,
            tried_timeline: false,
        }
    }
}

impl<T: Send + 'static> Artwork<T> {
    #[cfg(target_os = "linux")]
    pub(super) fn retain_generation(&mut self, generation: Option<u64>) {
        if self
            .request
            .as_ref()
            .is_some_and(|request| Some(request.generation) != generation)
        {
            *self = Self::default();
        }
    }

    pub(super) fn synchronize(
        &mut self,
        state: &Playback,
        samples: Option<&Samples>,
        thumbnail_preview_enabled: bool,
        prepare: fn(Vec<u8>) -> Option<T>,
    ) -> Option<&T> {
        let next = Request::read(state, thumbnail_preview_enabled);
        if self.request != next {
            *self = Self {
                task: next
                    .as_ref()
                    .and_then(|request| request.prepare_cover(prepare)),
                request: next,
                ..Self::default()
            };
        }
        let request = self.request.as_ref()?;
        match self.task.as_ref().map(|task| task.result.try_recv()) {
            Some(Ok(prepared)) => {
                self.task = None;
                self.prepared = prepared;
            }
            Some(Err(TryRecvError::Disconnected)) => self.task = None,
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        if self.prepared.is_none()
            && self.task.is_none()
            && !self.tried_timeline
            && let Some(seconds) = request.timeline_seconds
            && let Some(samples) = samples
            && let Some(bytes) = samples
                .controller
                .borrow()
                .artwork_sample(request.generation, seconds)
        {
            self.tried_timeline = true;
            let bytes = bytes.to_vec();
            self.task = Task::start(move |_| Some(bytes), prepare);
        }
        self.prepared.as_ref()
    }
}

#[derive(PartialEq)]
struct Request {
    generation: u64,
    media: PathBuf,
    cover: Option<Cover>,
    timeline_seconds: Option<f64>,
}

#[derive(Clone, PartialEq, Eq)]
enum Cover {
    External(PathBuf),
    Embedded(i64),
}

impl Request {
    fn read(state: &Playback, thumbnail_preview_enabled: bool) -> Option<Self> {
        if !state.phase.has_loaded_file() || state.engine_shutdown {
            return None;
        }
        let media = local_media_path(&state.playlist.current()?.filename)
            .filter(|path| path.is_absolute())?;
        let cover = state
            .tracks
            .iter()
            .find(|track| track.kind == TrackKind::Video && track.albumart)
            .and_then(|track| match &track.external_filename {
                Some(reference) => local_media_path(reference)
                    .filter(|path| path.is_absolute())
                    .map(Cover::External),
                None => Some(Cover::Embedded(track.id)),
            });
        let timeline_seconds = state.duration.filter(|duration| {
            thumbnail_preview_enabled
                && state.audio_status() == AudioStatus::Video
                && duration.is_finite()
                && *duration > 0.0
        });
        Some(Self {
            generation: state.generation,
            media,
            cover,
            timeline_seconds: timeline_seconds.map(|duration| (duration / 2.0).min(60.0)),
        })
    }

    fn prepare_cover<T: Send + 'static>(
        &self,
        prepare: fn(Vec<u8>) -> Option<T>,
    ) -> Option<Task<T>> {
        let cover = self.cover.clone()?;
        let media = self.media.clone();
        Task::start(
            move |cancel| match cover {
                Cover::External(path) => read_cover(&path),
                Cover::Embedded(id) => capture_video_artwork(
                    &crate::platform::playback_library(),
                    media.to_str()?,
                    id,
                    cancel,
                )
                .ok(),
            },
            prepare,
        )
    }
}

struct Task<T> {
    cancel: Arc<AtomicBool>,
    result: Receiver<Option<T>>,
}

impl<T: Send + 'static> Task<T> {
    fn start(
        work: impl FnOnce(&AtomicBool) -> Option<Vec<u8>> + Send + 'static,
        prepare: fn(Vec<u8>) -> Option<T>,
    ) -> Option<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (sender, result) = mpsc::channel();
        crate::background::spawn_named("riina-desktop-artwork", move || {
            let prepared = work(&worker_cancel)
                .filter(|_| !worker_cancel.load(Ordering::Acquire))
                .and_then(prepare);
            let _ = sender.send(prepared);
        })
        .ok()?;
        Some(Self { cancel, result })
    }
}

impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

fn read_cover(path: &Path) -> Option<Vec<u8>> {
    if !path.is_file() {
        return None;
    }
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    let cover = if image.width().max(image.height()) > 768 {
        image.thumbnail(768, 768)
    } else {
        image
    }
    .into_rgb8();
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85)
        .encode_image(&cover)
        .ok()?;
    Some(bytes)
}

#[cfg(test)]
pub(super) fn playback_with_external_cover() -> Playback {
    let cover = riina_test_support::fixture("preview-rgb16.png").unwrap();
    Playback {
        generation: 1,
        phase: riina_core::Phase::Paused,
        paused: true,
        playlist: vec![riina_core::PlaylistEntry {
            id: 2,
            filename: cover
                .with_file_name("Audio.ogg")
                .to_string_lossy()
                .into_owned(),
            title: None,
            current: true,
            playing: true,
        }]
        .into(),
        tracks: serde_json::from_value::<Vec<riina_core::Track>>(serde_json::json!([{
            "id": 1,
            "type": "video",
            "albumart": true,
            "external-filename": cover,
        }]))
        .unwrap()
        .into(),
        ..Playback::default()
    }
}
