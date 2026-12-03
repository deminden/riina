//! Decode an attached picture without changing the active player's video track.

use riina_core::CapturedFrame;
use riina_mpv::thumbnail_generator::{Event, Generator};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::TryRecvError,
    },
    thread,
    time::Duration,
};

pub(in crate::platform) fn capture_video_artwork(
    library: &Path,
    media: &str,
    track_id: i64,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let mut generator = Generator::start_for_video_track(library, media, 768, track_id)?;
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
