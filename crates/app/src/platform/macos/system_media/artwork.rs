//! Own the current Now Playing cover and asynchronous fallbacks.

use super::NowPlayingSnapshot;
use crate::{
    file_actions::local_media_path,
    platform::system_media_session::{
        artwork::{CoverSource, capture_video_artwork, first_cover},
        artwork_geometry::{artwork_bounds, center_crop},
    },
    thumbnail_preview::Controller as ThumbnailCache,
};
use block2::RcBlock;
use objc2::{
    AnyThread,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::NSImage;
use objc2_core_foundation::{
    CFBoolean, CFData, CFDictionary, CFMutableData, CFNumber, CFRetained, CFString, CFType, CFURL,
    CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSError, NSString, NSURL, NSUserDefaults};
use objc2_image_io::{CGImageDestination, CGImageSource};
use objc2_media_player::MPMediaItemArtwork;
use objc2_quick_look_thumbnailing::{
    QLThumbnailGenerationRequest, QLThumbnailGenerationRequestRepresentationTypes,
    QLThumbnailGenerator, QLThumbnailRepresentation,
};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    ptr::NonNull,
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::Duration,
};

pub(super) struct Artwork {
    library: PathBuf,
    artwork_task: Option<GeneratedArtworkTask>,
    preferred_artwork: Option<Retained<MPMediaItemArtwork>>,
    timeline_samples: Weak<RefCell<ThumbnailCache>>,
    timeline_artwork: Option<TimelineArtwork>,
}

impl Artwork {
    pub(super) fn new(library: PathBuf) -> Self {
        Self {
            library,
            artwork_task: None,
            preferred_artwork: None,
            timeline_samples: Weak::new(),
            timeline_artwork: None,
        }
    }

    pub(super) fn switch_timeline(&mut self, samples: Option<&Rc<RefCell<ThumbnailCache>>>) {
        self.timeline_samples = samples.map_or_else(Weak::new, Rc::downgrade);
    }

    pub(super) fn current(&self) -> Option<&Retained<MPMediaItemArtwork>> {
        self.preferred_artwork.as_ref().or_else(|| {
            self.timeline_artwork
                .as_ref()
                .and_then(|stored| stored.image.as_ref())
        })
    }

    pub(super) fn clear(&mut self) {
        self.artwork_task.take();
        self.preferred_artwork = None;
        self.timeline_artwork = None;
    }

    pub(super) fn synchronize(
        &mut self,
        previous: Option<&NowPlayingSnapshot>,
        snapshot: &NowPlayingSnapshot,
    ) -> bool {
        let source_changed = previous.is_none_or(|previous| {
            previous.generation != snapshot.generation
                || previous.artwork_enabled != snapshot.artwork_enabled
                || previous.covers != snapshot.covers
                || previous.asset_url != snapshot.asset_url
        });
        if source_changed {
            self.reset_artwork(snapshot);
        }
        let preferred_changed = self.refresh_preferred_artwork(snapshot.generation);
        let timeline_changed = self.refresh_timeline_artwork(snapshot);
        source_changed || preferred_changed || timeline_changed
    }

    fn reset_artwork(&mut self, snapshot: &NowPlayingSnapshot) {
        self.clear();
        if !snapshot.artwork_enabled {
            return;
        }
        let media = snapshot
            .asset_url
            .as_deref()
            .and_then(local_media_path)
            .filter(|path| path.is_absolute());
        if media.is_some()
            || snapshot
                .covers
                .iter()
                .any(|cover| matches!(cover, CoverSource::External(_)))
        {
            match GeneratedArtworkTask::start(
                self.library.clone(),
                media,
                snapshot.covers.clone(),
                snapshot.generation,
            ) {
                Ok(task) => self.artwork_task = Some(task),
                Err(error) => crate::diagnostics::warn!("{error}"),
            }
        }
    }

    fn refresh_preferred_artwork(&mut self, generation: u64) -> bool {
        let Some(task) = self
            .artwork_task
            .as_ref()
            .filter(|task| task.generation == generation)
        else {
            return false;
        };
        match task.try_recv() {
            Err(mpsc::TryRecvError::Empty) => false,
            Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                self.artwork_task.take();
                false
            }
            Ok(Some(bytes)) => {
                self.artwork_task.take();
                self.preferred_artwork = now_playing_artwork_data(&bytes);
                self.preferred_artwork.is_some()
            }
        }
    }

    fn refresh_timeline_artwork(&mut self, snapshot: &NowPlayingSnapshot) -> bool {
        let (Some(samples), Some(seconds)) =
            (self.timeline_samples.upgrade(), snapshot.timeline_position)
        else {
            return self.timeline_artwork.take().is_some();
        };
        if self.preferred_artwork.is_some() {
            return self.timeline_artwork.take().is_some();
        }
        let Ok(cache) = samples.try_borrow() else {
            return false;
        };
        let key = (
            snapshot.generation,
            cache.sample_revision(),
            seconds.to_bits(),
        );
        if self
            .timeline_artwork
            .as_ref()
            .is_some_and(|stored| stored.key == key)
        {
            return false;
        }
        let Some(bytes) = cache
            .artwork_sample(snapshot.generation, seconds)
            .map(<[u8]>::to_vec)
        else {
            return self.timeline_artwork.take().is_some();
        };
        drop(cache);
        let image = now_playing_artwork_data(&bytes);
        let changed = image.is_some()
            || self
                .timeline_artwork
                .as_ref()
                .is_some_and(|stored| stored.image.is_some());
        self.timeline_artwork = Some(TimelineArtwork { key, image });
        changed
    }
}

struct GeneratedArtworkTask {
    generation: u64,
    cancel: Arc<AtomicBool>,
    receiver: Receiver<Option<Vec<u8>>>,
}

impl GeneratedArtworkTask {
    fn start(
        library: PathBuf,
        media: Option<PathBuf>,
        covers: Vec<CoverSource>,
        generation: u64,
    ) -> Result<Self, String> {
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (sender, receiver) = mpsc::channel();
        // Artwork extraction and cancellation never block the application UI thread.
        crate::background::spawn_named("riina-now-playing-artwork", move || {
            let result = autoreleasepool(|_| {
                capture_now_playing_artwork(&library, media.as_deref(), &covers, &worker_cancel)
            });
            // The owner can drop the result receiver while canceling artwork.
            let _ = sender.send(result);
        })
        .map_err(|error| format!("Could not start Now Playing artwork extraction: {error}"))?;
        Ok(Self {
            generation,
            cancel,
            receiver,
        })
    }

    fn try_recv(&self) -> Result<Option<Vec<u8>>, mpsc::TryRecvError> {
        self.receiver.try_recv()
    }
}

impl Drop for GeneratedArtworkTask {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

struct TimelineArtwork {
    key: (u64, u64, u64),
    image: Option<Retained<MPMediaItemArtwork>>,
}

pub(super) fn is_enabled() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str("enableNowPlayingArtwork");
    if defaults.objectForKey(&key).is_none() {
        return true;
    }
    defaults.boolForKey(&key)
}

fn external_cover(path: &Path) -> Option<Vec<u8>> {
    let url = CFURL::from_file_path(path.to_str()?)?;
    // SAFETY: the retained URL references a local file for the decoder call.
    let source = unsafe { CGImageSource::with_url(&url, None) }?;
    let image = thumbnail_image(&source)?;
    encode_cgimage(&image, "public.png").ok()
}

fn now_playing_artwork_data(bytes: &[u8]) -> Option<Retained<MPMediaItemArtwork>> {
    let data = CFData::from_bytes(bytes);
    // SAFETY: the copied bytes remain valid for the source creation.
    let source = unsafe { CGImageSource::with_data(&data, None) }?;
    artwork_from_source(&source)
}

fn artwork_from_source(source: &CGImageSource) -> Option<Retained<MPMediaItemArtwork>> {
    let image = thumbnail_image(source)?;
    let dimensions = [
        CGImage::width(Some(&image)) as f64,
        CGImage::height(Some(&image)) as f64,
    ];
    let [width, height] = artwork_bounds(dimensions)?;
    let request_handler: RcBlock<dyn Fn(CGSize) -> NonNull<NSImage>> =
        RcBlock::new(move |size: CGSize| {
            let crop = center_crop(dimensions, [size.width, size.height]);
            let cropped = crop.and_then(|[x, y, width, height]| {
                CGImage::with_image_in_rect(
                    Some(&image),
                    CGRect::new(CGPoint::new(x, y), CGSize::new(width, height)),
                )
            });
            let prepared = cropped.as_deref().unwrap_or(&image);
            let size = crop.map_or_else(|| CGSize::new(dimensions[0], dimensions[1]), |_| size);
            let result = NSImage::initWithCGImage_size(NSImage::alloc(), prepared, size);
            // The block returns the new image at +0 under the Cocoa calling convention.
            NonNull::new(Retained::autorelease_return(result)).expect("Retained image is non-null")
        });
    // SAFETY: the copied block owns the immutable decoded image and returns a live NSImage.
    Some(unsafe {
        MPMediaItemArtwork::initWithBoundsSize_requestHandler(
            MPMediaItemArtwork::alloc(),
            CGSize::new(width, height),
            &request_handler,
        )
    })
}

fn thumbnail_image(source: &CGImageSource) -> Option<CFRetained<CGImage>> {
    // ImageIO limits the decoded size and applies the embedded orientation.
    let thumbnail = image_source_thumbnail_options();
    // SAFETY: the source and thumbnail options remain live for the synchronous decode.
    unsafe { source.thumbnail_at_index(0, Some(thumbnail.as_opaque())) }
}

fn image_source_thumbnail_options() -> CFRetained<CFDictionary<CFType, CFType>> {
    let create_key = CFString::from_str("kCGImageSourceCreateThumbnailFromImageAlways");
    let transform_key = CFString::from_str("kCGImageSourceCreateThumbnailWithTransform");
    let size_key = CFString::from_str("kCGImageSourceThumbnailMaxPixelSize");
    let maximum_size = CFNumber::new_isize(768);
    CFDictionary::from_slices(
        &[
            create_key.as_ref(),
            transform_key.as_ref(),
            size_key.as_ref(),
        ],
        &[
            CFBoolean::new(true).as_ref(),
            CFBoolean::new(true).as_ref(),
            maximum_size.as_ref(),
        ],
    )
}

fn capture_now_playing_artwork(
    library: &Path,
    media: Option<&Path>,
    covers: &[CoverSource],
    cancel: &AtomicBool,
) -> Option<Vec<u8>> {
    let media = media.and_then(Path::to_str);
    first_cover(covers, cancel, |cover| match cover {
        CoverSource::External(path) => external_cover(path),
        CoverSource::Embedded(id) => capture_video_artwork(library, media?, *id, cancel).ok(),
    })
    .or_else(|| capture_quick_look_artwork(media?, cancel).ok())
}

fn capture_quick_look_artwork(media: &str, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    if cancel.load(Ordering::Acquire) {
        return Err("Now Playing artwork extraction was cancelled".into());
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(media));
    let mut last_error = "Quick Look did not produce a thumbnail".to_owned();
    for _ in 0..3 {
        match capture_quick_look_request(&url, cancel) {
            Ok(bytes) => return Ok(bytes),
            Err(error) if error == "Now Playing artwork extraction was cancelled" => {
                return Err(error);
            }
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

fn capture_quick_look_request(url: &NSURL, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    if cancel.load(Ordering::Acquire) {
        return Err("Now Playing artwork extraction was cancelled".into());
    }
    // SAFETY: the retained local URL and fixed positive size describe this request.
    let request = unsafe {
        QLThumbnailGenerationRequest::initWithFileAtURL_size_scale_representationTypes(
            QLThumbnailGenerationRequest::alloc(),
            url,
            CGSize::new(2000.0, 2000.0),
            1.0,
            QLThumbnailGenerationRequestRepresentationTypes::LowQualityThumbnail,
        )
    };
    // SAFETY: Quick Look returns its retained shared generator for background work.
    let generator = unsafe { QLThumbnailGenerator::sharedGenerator() };
    let (sender, receiver) = mpsc::sync_channel(1);
    let completion: RcBlock<dyn Fn(*mut QLThumbnailRepresentation, *mut NSError)> = RcBlock::new(
        move |representation: *mut QLThumbnailRepresentation, _error: *mut NSError| {
            let result = if representation.is_null() {
                Err("Quick Look did not produce a thumbnail".to_owned())
            } else {
                // SAFETY: Quick Look supplies a live representation for this callback.
                let representation = unsafe { &*representation };
                // SAFETY: the callback keeps the representation alive until encoding finishes.
                let image = unsafe { representation.CGImage() };
                encode_cgimage(&image, "public.jpeg")
            };
            // Quick Look can finish after the worker has cancelled the request.
            let _ = sender.try_send(result);
        },
    );
    // SAFETY: the request is retained until completion and Quick Look copies the block.
    unsafe {
        generator.generateBestRepresentationForRequest_completionHandler(&request, &completion)
    };
    loop {
        if cancel.load(Ordering::Acquire) {
            // SAFETY: both objects are retained through this call. Quick Look
            // owns the copied block and can finish independently of the worker.
            unsafe { generator.cancelRequest(&request) };
            return Err("Now Playing artwork extraction was cancelled".into());
        }
        match receiver.recv_timeout(Duration::from_millis(50)) {
            Ok(result) => {
                if cancel.load(Ordering::Acquire) {
                    return Err("Now Playing artwork extraction was cancelled".into());
                }
                return result;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("Quick Look stopped before returning a thumbnail".into());
            }
        }
    }
}

fn encode_cgimage(image: &CGImage, format: &str) -> Result<Vec<u8>, String> {
    let output = CFMutableData::new(None, 0).ok_or("Could not allocate artwork data")?;
    let image_type = CFString::from_str(format);
    // SAFETY: the destination writes one image into the retained mutable data.
    let destination = unsafe { CGImageDestination::with_data(&output, &image_type, 1, None) }
        .ok_or("Could not create an artwork encoder")?;
    // SAFETY: image and destination remain alive for the duration of the encoding call.
    unsafe { destination.add_image(image, None) };
    // SAFETY: finalization completes the single-image destination before reading its data.
    if !unsafe { destination.finalize() } {
        return Err("Could not encode artwork".into());
    }
    let data: &CFData = output.as_ref();
    let length =
        usize::try_from(data.length()).map_err(|_| "Encoded artwork has an invalid length")?;
    if length == 0 {
        return Err("Encoded artwork is empty".into());
    }
    // SAFETY: CFData owns this pointer and it remains valid while output is retained.
    let bytes = unsafe { std::slice::from_raw_parts(data.byte_ptr(), length) };
    Ok(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_player_artwork_returns_the_requested_image_size() {
        let fixture = riina_test_support::fixture("preview-rgb16.png").unwrap();
        let covers = [
            CoverSource::External(fixture.with_extension("missing")),
            CoverSource::External(fixture),
        ];
        let bytes = capture_now_playing_artwork(
            Path::new("unused-engine"),
            None,
            &covers,
            &AtomicBool::new(false),
        )
        .unwrap();
        let artwork = now_playing_artwork_data(&bytes).unwrap();
        let requested = CGSize::new(72.0, 40.0);
        // SAFETY: the retained artwork owns a valid callback for this positive size.
        let image = unsafe { artwork.imageWithSize(requested) }.unwrap();
        assert_eq!(image.size(), requested);
    }
}
