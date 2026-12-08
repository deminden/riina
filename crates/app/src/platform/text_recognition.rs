//! Access native text recognition without making paused-frame logic platform-specific.

use riina_core::{CapturedFrame, video_controls::Rotation};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(crate) struct Input {
    pub(crate) pixels: CapturedFrame,
    pub(crate) capture_rotation: Rotation,
}

impl Input {
    pub(crate) fn upright_size(&self) -> riina_core::window_aspect::PixelSize {
        let frame = &self.pixels;
        if matches!(
            self.capture_rotation,
            Rotation::Clockwise90 | Rotation::Clockwise270
        ) {
            riina_core::window_aspect::PixelSize {
                width: frame.height,
                height: frame.width,
            }
        } else {
            riina_core::window_aspect::PixelSize {
                width: frame.width,
                height: frame.height,
            }
        }
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn upright_pixel_offset(&self, x: u32, y: u32) -> usize {
        let frame = &self.pixels;
        let (x, y) = match self.capture_rotation {
            Rotation::Zero => (x, y),
            Rotation::Clockwise90 => (frame.width - 1 - y, x),
            Rotation::Clockwise180 => (frame.width - 1 - x, frame.height - 1 - y),
            Rotation::Clockwise270 => (y, frame.height - 1 - x),
        };
        (y as usize * frame.width as usize + x as usize) * 4
    }
}

#[cfg(target_os = "macos")]
pub(crate) use super::macos::text_recognition::{check_availability, recognize};
#[cfg(target_os = "linux")]
pub(crate) use super::unix::text_recognition::{check_availability, recognize};
#[cfg(target_os = "windows")]
pub(crate) use super::windows::text_recognition::{check_availability, recognize};

pub(crate) const SUPPORTED: bool = cfg!(any(
    target_os = "linux",
    target_os = "windows",
    target_os = "macos"
));

#[derive(Clone, Default)]
pub(crate) struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    pub(crate) fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Region {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub(crate) fn check_availability(
    _complete: impl FnOnce(bool) + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub(crate) fn recognize(
    _frame: Input,
    _cancellation: Cancellation,
    _complete: impl FnOnce(Result<Vec<Region>, String>) + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[test]
    fn gpu_capture_pixels_are_sampled_in_upright_order() {
        let frame = CapturedFrame::new(2, 3, 8, &[0; 24]).unwrap();
        for (capture_rotation, expected) in [
            (Rotation::Zero, [0, 1, 2, 3, 4, 5]),
            (Rotation::Clockwise90, [1, 3, 5, 0, 2, 4]),
            (Rotation::Clockwise180, [5, 4, 3, 2, 1, 0]),
            (Rotation::Clockwise270, [4, 2, 0, 5, 3, 1]),
        ] {
            let input = Input {
                pixels: frame.clone(),
                capture_rotation,
            };
            let riina_core::window_aspect::PixelSize { width, height } = input.upright_size();
            for y in 0..height {
                for x in 0..width {
                    assert_eq!(
                        input.upright_pixel_offset(x, y) / 4,
                        expected[(y * width + x) as usize]
                    );
                }
            }
        }
    }
}
