//! Decode an attached picture without changing the active player's video track.

use crate::file_actions::local_media_path;
use riina_core::{CapturedFrame, Playback, TrackKind, music_mode::AudioStatus};
use riina_mpv::thumbnail_generator::{Event, Generator};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::TryRecvError,
    },
    thread,
    time::Duration,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::platform) enum CoverSource {
    External(PathBuf),
    Embedded(i64),
}

pub(in crate::platform) fn cover_sources(
    state: &Playback,
) -> impl Iterator<Item = CoverSource> + '_ {
    state
        .tracks
        .iter()
        .filter(|track| track.kind == TrackKind::Video && track.albumart)
        .filter_map(|track| match &track.external_filename {
            Some(filename) => local_media_path(filename)
                .filter(|path| path.is_absolute())
                .map(CoverSource::External),
            None if !track.external => Some(CoverSource::Embedded(track.id)),
            None => None,
        })
}

pub(in crate::platform) fn first_cover<T>(
    covers: &[CoverSource],
    cancel: &AtomicBool,
    prepare: impl FnMut(&CoverSource) -> Option<T>,
) -> Option<T> {
    covers
        .iter()
        .take_while(|_| !cancel.load(Ordering::Acquire))
        .find_map(prepare)
}

pub(in crate::platform) fn timeline_artwork_position(
    state: &Playback,
    preview_enabled: bool,
) -> Option<f64> {
    const LONG_VIDEO_POSITION: f64 = 60.0;
    if !preview_enabled || state.audio_status() != AudioStatus::Video {
        return None;
    }
    let duration = state.duration.unwrap_or(2.0 * LONG_VIDEO_POSITION);
    (duration.is_finite() && duration > 0.0).then_some((duration / 2.0).min(LONG_VIDEO_POSITION))
}

pub(in crate::platform) fn capture_video_artwork(
    library: &Path,
    media: &str,
    track_id: i64,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let generator = Generator::start_for_video_track(library, media, 768, track_id)?;
    loop {
        if cancel.load(Ordering::Acquire) {
            generator.cancel();
            return Err("Now Playing artwork extraction was cancelled".into());
        }
        match generator.try_recv() {
            Ok(Event::Sample(sample)) => {
                generator.cancel();
                return encode_artwork_jpeg(&sample.frame);
            }
            Ok(Event::Finished(Ok(()))) => {
                return Err("The artwork track produced no video frame".into());
            }
            Ok(Event::Finished(Err(error))) => return Err(error.to_string()),
            Err(TryRecvError::Empty) => thread::sleep(Duration::from_millis(20)),
            Err(TryRecvError::Disconnected) => {
                return Err("The artwork decoder stopped unexpectedly".into());
            }
        }
    }
}

fn encode_artwork_jpeg(frame: &CapturedFrame) -> Result<Vec<u8>, String> {
    let expected = (frame.width as usize)
        .checked_mul(frame.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or("The artwork frame is too large")?;
    if frame.rgba.len() != expected {
        return Err("The artwork frame has incomplete RGBA pixels".into());
    }
    let mut rgb = Vec::with_capacity(expected / 4 * 3);
    for pixel in frame.rgba.as_chunks::<4>().0 {
        rgb.extend_from_slice(&pixel[..3]);
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85)
        .encode(
            &rgb,
            frame.width,
            frame.height,
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|error| format!("Could not encode embedded artwork: {error}"))?;
    Ok(jpeg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_artwork_uses_the_midpoint_or_the_reference_sixty_second_sample() {
        let tracks = serde_json::from_value::<Vec<riina_core::Track>>(serde_json::json!([{
            "id": 1,
            "type": "video",
            "selected": true,
        }]))
        .unwrap();
        let mut video = Playback {
            tracks: tracks.into(),
            ..Playback::default()
        };
        assert_eq!(timeline_artwork_position(&video, true), Some(60.0));
        video.duration = Some(42.0);
        assert_eq!(timeline_artwork_position(&video, true), Some(21.0));
        video.duration = Some(300.0);
        assert_eq!(timeline_artwork_position(&video, true), Some(60.0));
        assert_eq!(timeline_artwork_position(&video, false), None);
        assert_eq!(timeline_artwork_position(&Playback::default(), true), None);
    }

    #[test]
    fn a_cancelled_cover_lookup_does_not_try_additional_tracks() {
        let cancelled = AtomicBool::new(false);
        let result = first_cover(
            &[CoverSource::Embedded(3), CoverSource::Embedded(4)],
            &cancelled,
            |candidate| {
                assert_eq!(candidate, &CoverSource::Embedded(3));
                cancelled.store(true, Ordering::Release);
                None::<Vec<u8>>
            },
        );
        assert!(result.is_none());
    }
}
