//! Prepare desktop artwork for the current playback generation.

use super::artwork::{
    CoverSource, capture_video_artwork, cover_sources, first_cover, timeline_artwork_position,
};
use crate::{file_actions::local_media_path, platform::player_thumbnails::Samples};
use riina_core::Playback;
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
            self.task = Task::start(move |_| prepare(bytes));
        }
        self.prepared.as_ref()
    }
}

#[derive(PartialEq)]
struct Request {
    generation: u64,
    media: Option<PathBuf>,
    covers: Vec<CoverSource>,
    timeline_seconds: Option<f64>,
}

impl Request {
    fn read(state: &Playback, thumbnail_preview_enabled: bool) -> Option<Self> {
        if !state.phase.has_loaded_file() || state.engine_shutdown {
            return None;
        }
        let media =
            local_media_path(&state.playlist.current()?.filename).filter(|path| path.is_absolute());
        let covers = cover_sources(state)
            .filter(|cover| media.is_some() || matches!(cover, CoverSource::External(_)))
            .collect::<Vec<_>>();
        let timeline_seconds = media
            .as_ref()
            .and_then(|_| timeline_artwork_position(state, thumbnail_preview_enabled));
        if covers.is_empty() && timeline_seconds.is_none() {
            return None;
        }
        Some(Self {
            generation: state.generation,
            media,
            covers,
            timeline_seconds,
        })
    }

    fn prepare_cover<T: Send + 'static>(
        &self,
        prepare: fn(Vec<u8>) -> Option<T>,
    ) -> Option<Task<T>> {
        if self.covers.is_empty() {
            return None;
        }
        let covers = self.covers.clone();
        let media = self.media.clone();
        Task::start(move |cancel| {
            first_cover(&covers, cancel, |cover| {
                let bytes = match cover {
                    CoverSource::External(path) => read_cover(path),
                    CoverSource::Embedded(id) => capture_video_artwork(
                        &crate::platform::playback_library(),
                        media.as_ref()?.to_str()?,
                        *id,
                        cancel,
                    )
                    .ok(),
                }?;
                prepare(bytes)
            })
        })
    }
}

struct Task<T> {
    cancel: Arc<AtomicBool>,
    result: Receiver<Option<T>>,
}

impl<T: Send + 'static> Task<T> {
    fn start(work: impl FnOnce(&AtomicBool) -> Option<T> + Send + 'static) -> Option<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (sender, result) = mpsc::channel();
        crate::background::spawn_named("riina-desktop-artwork", move || {
            let prepared = work(&worker_cancel).filter(|_| !worker_cancel.load(Ordering::Acquire));
            // The requester may have stopped waiting; the reply then has no recipient.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_can_use_the_next_decodable_local_cover() {
        let fixture = riina_test_support::fixture("preview-rgb16.png").unwrap();
        let mut state = playback_with_external_cover();
        state.playlist = vec![riina_core::PlaylistEntry {
            id: 2,
            filename: "https://example.test/stream.ogg".into(),
            title: None,
            current: true,
            playing: true,
        }]
        .into();
        state.tracks = serde_json::from_value::<Vec<riina_core::Track>>(serde_json::json!([
            {"id": 1, "type": "video", "albumart": true},
            {
                "id": 2, "type": "video", "albumart": true, "external": true,
                "external-filename": fixture.with_extension("missing"),
            },
            {
                "id": 3, "type": "video", "albumart": true, "external": true,
                "external-filename": fixture,
            },
        ]))
        .unwrap()
        .into();
        let request = Request::read(&state, true).unwrap();
        assert!(request.media.is_none());
        assert_eq!(request.covers.len(), 2);
        assert_eq!(request.timeline_seconds, None);
        let task = request.prepare_cover(Some).unwrap();
        let bytes = task
            .result
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert!(image::load_from_memory(&bytes).is_ok());
    }
}
