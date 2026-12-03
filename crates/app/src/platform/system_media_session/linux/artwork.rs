//! Own the local image advertised to other MPRIS applications.

use super::super::artwork::capture_video_artwork;
use crate::{file_actions::local_media_path, platform::player_thumbnails::Samples};
use riina_core::{Playback, TrackKind, music_mode::AudioStatus};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
};
use tempfile::NamedTempFile;

#[derive(Default)]
pub(super) struct Artwork {
    request: Option<Request>,
    task: Option<Task>,
    file: Option<Published>,
    tried_timeline: bool,
}

impl Artwork {
    pub(super) fn synchronize(
        &mut self,
        state: &Playback,
        samples: Option<&Samples>,
        thumbnail_preview_enabled: bool,
    ) -> Option<String> {
        let next = Request::read(state, thumbnail_preview_enabled);
        if self.request != next {
            *self = Self {
                task: next.as_ref().and_then(Request::prepare_cover),
                request: next,
                ..Self::default()
            };
        }
        let request = self.request.as_ref()?;
        match self.task.as_ref().map(|task| task.result.try_recv()) {
            Some(Ok(file)) => {
                self.task = None;
                self.file = file;
            }
            Some(Err(TryRecvError::Disconnected)) => self.task = None,
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        if self.file.is_none()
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
            self.task = Task::start(move |_| Some(bytes));
        }
        self.file.as_ref().map(|file| file.uri.clone())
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

    fn prepare_cover(&self) -> Option<Task> {
        let cover = self.cover.clone()?;
        let media = self.media.clone();
        Task::start(move |cancel| match cover {
            Cover::External(path) => read_cover(&path),
            Cover::Embedded(id) => capture_video_artwork(
                &crate::platform::playback_library(),
                media.to_str()?,
                id,
                cancel,
            )
            .ok(),
        })
    }
}

struct Task {
    cancel: Arc<AtomicBool>,
    result: Receiver<Option<Published>>,
}

impl Task {
    fn start(work: impl FnOnce(&AtomicBool) -> Option<Vec<u8>> + Send + 'static) -> Option<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (sender, result) = mpsc::channel();
        crate::background::spawn_named("riina-mpris-artwork", move || {
            let file = work(&worker_cancel)
                .filter(|_| !worker_cancel.load(Ordering::Acquire))
                .and_then(|bytes| Published::write(&bytes));
            let _ = sender.send(file);
        })
        .ok()?;
        Some(Self { cancel, result })
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

struct Published {
    uri: String,
    _file: NamedTempFile,
}

impl Published {
    fn write(bytes: &[u8]) -> Option<Self> {
        let mut file = tempfile::Builder::new()
            .prefix("riina-mpris-")
            .suffix(".jpg")
            .tempfile()
            .ok()?;
        file.write_all(bytes).ok()?;
        let uri = url::Url::from_file_path(file.path()).ok()?.into();
        Some(Self { uri, _file: file })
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
mod tests {
    use super::*;
    use riina_core::{Phase, PlaylistEntry};
    use std::{
        thread,
        time::{Duration, Instant},
    };

    #[test]
    fn external_cover_is_published_for_its_generation_and_removed_on_replacement() {
        let cover = riina_test_support::fixture("preview-rgb16.png").unwrap();
        let mut state = Playback {
            generation: 1,
            phase: Phase::Paused,
            playlist: vec![PlaylistEntry {
                id: 2,
                filename: cover
                    .with_file_name("audio.ogg")
                    .to_string_lossy()
                    .into_owned(),
                title: None,
                playing: true,
                current: true,
            }]
            .into(),
            tracks: serde_json::from_value(serde_json::json!([{
                "id": 1,
                "type": "video",
                "albumart": true,
                "external-filename": cover,
            }]))
            .unwrap(),
            ..Playback::default()
        };
        let mut artwork = Artwork::default();
        let deadline = Instant::now() + Duration::from_secs(3);
        let uri = loop {
            if let Some(uri) = artwork.synchronize(&state, None, false) {
                break uri;
            }
            assert!(
                Instant::now() < deadline,
                "cover worker did not publish an image"
            );
            thread::sleep(Duration::from_millis(10));
        };
        let file = url::Url::parse(&uri).unwrap().to_file_path().unwrap();
        let decoded = image::open(&file).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (96, 64));
        assert_eq!(artwork.synchronize(&state, None, false), Some(uri));

        state.generation += 1;
        state.tracks = Default::default();
        assert_eq!(artwork.synchronize(&state, None, false), None);
        assert!(!file.exists());
    }
}
