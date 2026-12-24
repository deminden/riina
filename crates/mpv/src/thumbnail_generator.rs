//! Independent, paused libmpv decoder used for timeline thumbnails.
//! It never seeks or changes state on the player's audible playback instance.

use crate::{CommandSender, EngineError, Player, StartupOptions};
use riina_core::{CapturedFrame, Command, FileFeedback, FrameError, Phase, Playback, TrackKind};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const SAMPLE_COUNT: u32 = 100;
const EVENT_QUEUE_CAPACITY: usize = 4;
/// A short video with few keyframes could otherwise keep a processor core busy for minutes.
const EXACT_PICTURE_TIME: Duration = Duration::from_secs(5);
const MAX_THUMBNAIL_DIMENSION: u32 = 8192;

/// A picture of the timeline. A later sample with the same index is more exact and replaces it.
#[derive(Debug, Clone)]
pub struct Sample {
    pub index: u32,
    pub timestamp: f64,
    pub frame: Arc<CapturedFrame>,
}

#[derive(Debug)]
pub enum Event {
    Sample(Sample),
    Finished(Result<(), EngineError>),
}

struct CapturePlan {
    maximum_width: u32,
    video_track_id: Option<i64>,
    sample_intervals: u32,
    single_frame_time: Option<f64>,
}

/// Owns a separate silent decoder and its bounded progress stream.
pub struct Generator {
    cancel: Arc<AtomicBool>,
    events: Option<Receiver<Event>>,
    thread: Option<JoinHandle<()>>,
}

impl Generator {
    /// Begins extracting IINA's 101 evenly spaced preview frames without
    /// interrupting the player that is currently rendering and playing audio.
    pub fn start(library: &Path, media: &str, maximum_width: u32) -> Result<Self, EngineError> {
        Self::start_inner(library, media, maximum_width, None, SAMPLE_COUNT, None)
    }

    /// Captures one frame at the start of a media item without seeking the player.
    pub fn start_first_frame(
        library: &Path,
        media: &str,
        maximum_width: u32,
    ) -> Result<Self, EngineError> {
        Self::start_inner(library, media, maximum_width, None, 0, None)
    }

    /// Captures a single preview frame at the requested media time.
    pub fn start_at_time(
        library: &Path,
        media: &str,
        maximum_width: u32,
        seconds: f64,
    ) -> Result<Self, EngineError> {
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(EngineError::InvalidArgument {
                reason: "Thumbnail time must be a finite non-negative value",
            });
        }
        Self::start_inner(library, media, maximum_width, None, 0, Some(seconds))
    }

    /// Begins a one-media decode with the requested video track selected before capture.
    pub fn start_for_video_track(
        library: &Path,
        media: &str,
        maximum_width: u32,
        track_id: i64,
    ) -> Result<Self, EngineError> {
        if track_id <= 0 {
            return Err(EngineError::InvalidArgument {
                reason: "Video track IDs must be positive",
            });
        }
        Self::start_inner(library, media, maximum_width, Some(track_id), 0, None)
    }

    fn start_inner(
        library: &Path,
        media: &str,
        maximum_width: u32,
        video_track_id: Option<i64>,
        sample_intervals: u32,
        single_frame_time: Option<f64>,
    ) -> Result<Self, EngineError> {
        if !Path::new(media).is_absolute() && !media.contains("://") {
            return Err(EngineError::InvalidArgument {
                reason: "Thumbnail media paths must be absolute",
            });
        }
        if maximum_width == 0 || maximum_width > MAX_THUMBNAIL_DIMENSION {
            return Err(EngineError::InvalidArgument {
                reason: "Thumbnail width is outside the supported range",
            });
        }
        let library = library.to_path_buf();
        let media = media.to_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (sender, events) = mpsc::sync_channel(EVENT_QUEUE_CAPACITY);
        let thread = thread::Builder::new()
            .name("riina-thumbnails".into())
            .spawn(move || {
                let result = extract(
                    &library,
                    &media,
                    CapturePlan {
                        maximum_width,
                        video_track_id,
                        sample_intervals,
                        single_frame_time,
                    },
                    &sender,
                    &worker_cancel,
                );
                send_terminal_event(&sender, Event::Finished(result));
            })
            .map_err(EngineError::ThumbnailWorker)?;
        Ok(Self {
            cancel,
            events: Some(events),
            thread: Some(thread),
        })
    }

    /// Reads a generated frame or completion result without blocking the UI.
    #[expect(
        clippy::expect_used,
        reason = "Only Drop takes the event receiver from the generator"
    )]
    pub fn try_recv(&self) -> Result<Event, TryRecvError> {
        self.events
            .as_ref()
            .expect("thumbnail event stream remains available until drop")
            .try_recv()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Drop for Generator {
    fn drop(&mut self) {
        self.cancel();
        // Dropping the receiver wakes a worker blocked by backpressure before joining it.
        drop(self.events.take());
        if let Some(thread) = self.thread.take() {
            // Only waits for the worker to finish; its result is not needed.
            let _ = thread.join();
        }
    }
}

fn extract(
    library: &Path,
    media: &str,
    plan: CapturePlan,
    events: &SyncSender<Event>,
    cancel: &AtomicBool,
) -> Result<(), EngineError> {
    let CapturePlan {
        maximum_width,
        video_track_id,
        sample_intervals,
        single_frame_time,
    } = plan;
    let (state_sender, state_receiver) = mpsc::channel();
    let player = Player::start_with_options(
        library,
        true,
        StartupOptions {
            mpv: vec![
                ("audio".into(), "no".into()),
                // Frames return to memory for scaling. mpv decodes in software when
                // the hardware does not support the video.
                ("hwdec".into(), "auto-copy-safe".into()),
                // Samples between keyframes ask for an exact seek themselves.
                ("hr-seek".into(), "no".into()),
                // mpv would start one thread per processor core for each captured picture.
                ("zimg-threads".into(), "1".into()),
                // One picture at a time leaves nothing for more decoder threads to do.
                ("hwdec-threads".into(), "1".into()),
                // Each sample starts at a new position, so reading ahead is wasted.
                ("cache".into(), "no".into()),
                ("demuxer-readahead-secs".into(), "0".into()),
            ],
            reads_one_file: true,
            ..StartupOptions::default()
        },
        move |state| {
            // The requester may have stopped waiting; the reply then has no recipient.
            let _ = state_sender.send(state);
        },
    )?;
    let commands = player.command_sender();
    commands.send(Command::SetPauseWhenOpen(true))?;
    commands.send(Command::Load(media.to_owned()))?;
    let mut state = wait_for(&state_receiver, cancel, ready_for_thumbnail_capture)?;
    if let Some(track_id) = video_track_id {
        commands.send(Command::SelectTrack {
            kind: TrackKind::Video,
            id: Some(track_id),
        })?;
        state = wait_for(&state_receiver, cancel, |state| {
            state.tracks.iter().any(|track| {
                track.kind == TrackKind::Video && track.id == track_id && track.selected
            })
        })?;
    }
    let duration = state
        .duration
        .filter(|duration| duration.is_finite() && *duration > 0.0)
        .ok_or(EngineError::ThumbnailNoDuration)?;
    if state.track_list_observed
        && !state
            .tracks
            .iter()
            .any(|track| track.kind == TrackKind::Video)
    {
        return Err(EngineError::ThumbnailNoVideo);
    }

    let mut decoder = Decoder {
        commands,
        states: state_receiver,
        cancel,
        state,
        maximum_width,
    };
    let last_position = (duration - 0.001).max(0.0);
    let timestamp = |index: u32| {
        if index == 0 {
            single_frame_time.unwrap_or(0.0).min(last_position)
        } else {
            (duration * f64::from(index) / f64::from(sample_intervals)).min(last_position)
        }
    };
    let deliver = |index: u32, frame| {
        let sample = Sample {
            index,
            timestamp: timestamp(index),
            frame,
        };
        if send_event(events, Event::Sample(sample), cancel) {
            Ok(())
        } else {
            Err(EngineError::ThumbnailCancelled)
        }
    };

    if timestamp(0) > 0.0 {
        decoder.seek_exactly(timestamp(0))?;
    }
    let mut last_keyframe = decoder.capture()?;
    deliver(0, last_keyframe.clone())?;
    // The keyframe before a sample decodes far sooner than the sample itself, so these
    // pictures cover the whole timeline first.
    let mut repeated = vec![false; sample_intervals as usize + 1];
    for index in 1..=sample_intervals {
        decoder.seek_to_keyframe(timestamp(index), duration)?;
        let keyframe = decoder.capture()?;
        repeated[index as usize] = keyframe == last_keyframe;
        deliver(index, keyframe.clone())?;
        last_keyframe = keyframe;
    }
    // Exact pictures then replace the repeated ones for as long as that stays cheap.
    let started = Instant::now();
    for index in coarse_to_fine(sample_intervals) {
        if started.elapsed() >= EXACT_PICTURE_TIME {
            break;
        }
        if repeated[index as usize] {
            decoder.seek_exactly(timestamp(index))?;
            let exact = decoder.capture()?;
            deliver(index, exact)?;
        }
    }
    Ok(())
}

/// Every sample after the first, in an order that covers the timeline evenly at any point.
fn coarse_to_fine(last: u32) -> impl Iterator<Item = u32> {
    [8, 4, 2, 1].into_iter().flat_map(move |step| {
        (step..=last)
            .step_by(step as usize)
            .filter(move |index| step == 8 || index % (step * 2) != 0)
    })
}

/// The paused player that supplies the pictures of one media item.
struct Decoder<'a> {
    commands: CommandSender,
    states: Receiver<Arc<Playback>>,
    cancel: &'a AtomicBool,
    state: Arc<Playback>,
    maximum_width: u32,
}

impl Decoder<'_> {
    fn seek_to_keyframe(&mut self, seconds: f64, duration: f64) -> Result<(), EngineError> {
        if !self.state.timeline_seekable() {
            return self.seek_exactly(seconds);
        }
        self.seek(Command::SeekTimeline {
            fraction: seconds / duration,
            exact: false,
        })
    }

    fn seek_exactly(&mut self, seconds: f64) -> Result<(), EngineError> {
        self.seek(Command::Seek {
            seconds,
            absolute: true,
        })
    }

    fn seek(&mut self, command: Command) -> Result<(), EngineError> {
        let previous = self.state.completed_seeks;
        self.commands.send(command)?;
        self.state = wait_for(&self.states, self.cancel, |state| {
            state.completed_seeks > previous && !state.seeking && state.paused
        })?;
        Ok(())
    }

    fn capture(&mut self) -> Result<Arc<CapturedFrame>, EngineError> {
        let previous = self.state.captured_frame.revision;
        self.commands.send(Command::CaptureThumbnailFrame)?;
        self.state = wait_for(&self.states, self.cancel, |state| {
            state.captured_frame.revision > previous
        })?;
        let frame = self
            .state
            .captured_frame
            .frame
            .as_ref()
            .ok_or(EngineError::ThumbnailNoPixels)?;
        resize_frame(frame, self.maximum_width)
            .map(Arc::new)
            .map_err(EngineError::Frame)
    }
}

fn ready_for_thumbnail_capture(state: &Playback) -> bool {
    // Pause and duration can arrive before the first frame. Video geometry
    // arrives in separate property observations.
    state.phase == Phase::Paused
        && state.duration.is_some()
        && matches!(state.file_feedback, FileFeedback::Restarted(_))
}

fn wait_for(
    receiver: &Receiver<Arc<Playback>>,
    cancel: &AtomicBool,
    predicate: impl Fn(&Playback) -> bool,
) -> Result<Arc<Playback>, EngineError> {
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(EngineError::ThumbnailCancelled);
        }
        match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(state) => {
                if let Some(error) = state.error() {
                    return Err(EngineError::Thumbnail {
                        message: error.to_owned(),
                    });
                }
                if predicate(&state) {
                    return Ok(state);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(EngineError::ThumbnailStopped);
            }
        }
    }
}

fn send_event(sender: &SyncSender<Event>, mut event: Event, cancel: &AtomicBool) -> bool {
    loop {
        if cancel.load(Ordering::Acquire) {
            return false;
        }
        match sender.try_send(event) {
            Ok(()) => return true,
            Err(TrySendError::Disconnected(_)) => return false,
            Err(TrySendError::Full(returned)) => {
                event = returned;
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

fn send_terminal_event(sender: &SyncSender<Event>, mut event: Event) -> bool {
    loop {
        match sender.try_send(event) {
            Ok(()) => return true,
            Err(TrySendError::Disconnected(_)) => return false,
            Err(TrySendError::Full(returned)) => {
                event = returned;
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

fn resize_frame(frame: &CapturedFrame, maximum_width: u32) -> Result<CapturedFrame, FrameError> {
    let scale = (f64::from(maximum_width) / f64::from(frame.width))
        .min(f64::from(MAX_THUMBNAIL_DIMENSION) / f64::from(frame.height))
        .min(1.0);
    let width = (f64::from(frame.width) * scale).round().max(1.0) as u32;
    let height = (f64::from(frame.height) * scale).round().max(1.0) as u32;
    if (width, height) == (frame.width, frame.height) {
        return Ok(frame.clone());
    }

    // Every source pixel contributes, so fine detail does not turn into speckles.
    let columns = coverage(frame.width, width);
    let rows = coverage(frame.height, height);
    let source_stride = frame.width as usize * 4;
    let stride = width as usize * 4;
    let mut narrow = Vec::with_capacity(stride * frame.height as usize);
    for row in frame.rgba.chunks_exact(source_stride) {
        let row = row.as_chunks::<4>().0;
        for column in &columns {
            let mut sum = [0.0f32; 4];
            for (pixel, weight) in row[column.start..].iter().zip(&column.weights) {
                for (sum, value) in sum.iter_mut().zip(pixel) {
                    *sum += f32::from(*value) * weight;
                }
            }
            narrow.extend(sum);
        }
    }
    let mut pixels = Vec::with_capacity(stride * height as usize);
    let mut sums = vec![0.0f32; stride];
    for covered in &rows {
        sums.fill(0.0);
        for (row, weight) in narrow
            .chunks_exact(stride)
            .skip(covered.start)
            .zip(&covered.weights)
        {
            for (sum, value) in sums.iter_mut().zip(row) {
                *sum += value * weight;
            }
        }
        pixels.extend(sums.iter().map(|sum| sum.round() as u8));
    }
    CapturedFrame::new(width, height, stride, &pixels)
}

/// The source pixels under one target pixel, and the share each one covers.
struct Coverage {
    start: usize,
    weights: Vec<f32>,
}

fn coverage(source: u32, target: u32) -> Vec<Coverage> {
    let scale = f64::from(source) / f64::from(target);
    (0..target)
        .map(|index| {
            let start = f64::from(index) * scale;
            let end = (start + scale).min(f64::from(source));
            let first = start.floor() as u32;
            let last = (end.ceil() as u32).clamp(first + 1, source);
            Coverage {
                start: first as usize,
                weights: (first..last)
                    .map(|pixel| {
                        let covered = end.min(f64::from(pixel + 1)) - start.max(f64::from(pixel));
                        (covered.max(0.0) / (end - start)) as f32
                    })
                    .collect(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_native_playback_restart_before_requesting_the_first_frame() {
        let mut state = Playback {
            phase: Phase::Paused,
            duration: Some(5.0),
            file_feedback: FileFeedback::Loading,
            ..Playback::default()
        };
        assert!(!ready_for_thumbnail_capture(&state));
        state.file_feedback = FileFeedback::Restarted(std::time::Instant::now());
        assert!(ready_for_thumbnail_capture(&state));
    }

    #[test]
    fn downscaling_preserves_aspect_and_exact_rgba_storage() {
        let frame = CapturedFrame::new(4, 2, 16, &(0..32).collect::<Vec<u8>>()).unwrap();
        let scaled = resize_frame(&frame, 2).unwrap();
        assert_eq!((scaled.width, scaled.height), (2, 1));
        assert_eq!(scaled.rgba.len(), 8);
    }

    #[test]
    fn downscaling_averages_every_covered_pixel() {
        // A 1:3 reduction of alternating black and white columns must stay grey.
        let row = (0..9).flat_map(|x| [if x % 2 == 0 { 255 } else { 0 }, 90, 30, 255]);
        let frame = CapturedFrame::new(9, 3, 36, &row.collect::<Vec<u8>>().repeat(3)).unwrap();
        let scaled = resize_frame(&frame, 3).unwrap();
        assert_eq!((scaled.width, scaled.height), (3, 1));
        assert_eq!(
            scaled.rgba.as_ref(),
            [170, 90, 30, 255, 85, 90, 30, 255, 170, 90, 30, 255]
        );
        for target in 1..=9 {
            for covered in coverage(9, target) {
                let total: f32 = covered.weights.iter().sum();
                assert!((total - 1.0).abs() < 1e-5);
                assert!(covered.start + covered.weights.len() <= 9);
            }
        }
    }

    #[test]
    fn upscaling_is_skipped_and_tall_frames_stay_bounded() {
        let frame = CapturedFrame::new(2, 4, 8, &(0..32).collect::<Vec<u8>>()).unwrap();
        let unchanged = resize_frame(&frame, 4).unwrap();
        assert_eq!((unchanged.width, unchanged.height), (2, 4));
        let tall = CapturedFrame::new(1, 16_000, 4, &vec![0; 64_000]).unwrap();
        let bounded = resize_frame(&tall, 2).unwrap();
        assert_eq!(bounded.height, MAX_THUMBNAIL_DIMENSION);
    }

    #[test]
    fn exact_pictures_spread_over_the_timeline_and_reach_every_sample_once() {
        let order = coarse_to_fine(SAMPLE_COUNT).collect::<Vec<_>>();
        assert_eq!(order[..4], [8, 16, 24, 32]);
        assert_eq!(order[12..16], [4, 12, 20, 28]);
        let mut sorted = order;
        sorted.sort_unstable();
        assert!(sorted.into_iter().eq(1..=SAMPLE_COUNT));
        assert_eq!(coarse_to_fine(0).count(), 0);
    }

    #[test]
    fn cancellation_keeps_the_terminal_event_available() {
        let (sender, receiver) = mpsc::sync_channel(1);
        assert!(send_terminal_event(
            &sender,
            Event::Finished(Err(EngineError::ThumbnailCancelled))
        ));
        let Ok(Event::Finished(Err(error))) = receiver.try_recv() else {
            panic!("The cancelled worker did not publish its terminal event");
        };
        assert!(matches!(error, EngineError::ThumbnailCancelled));
        assert_eq!(error.to_string(), "Thumbnail extraction was cancelled");
    }
}
