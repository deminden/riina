//! Errors from thumbnail extraction for the timeline preview.

use std::fmt;

/// Why the timeline thumbnails could not be prepared or shown.
#[derive(Debug)]
pub(crate) enum ThumbnailError {
    /// The preview worker could not start.
    Start(std::io::Error),
    /// The thumbnail engine failed.
    Engine(riina_mpv::EngineError),
    /// The preview was cancelled before extraction finished.
    Cancelled,
    /// The extraction worker stopped without reporting a result.
    Stopped,
    /// An extracted frame did not hold whole RGBA pixels.
    IncompletePixels,
    /// A frame could not be encoded or decoded.
    Image(image::ImageError),
}

impl fmt::Display for ThumbnailError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Start(error) => write!(formatter, "Could not start thumbnail preview: {error}"),
            Self::Engine(error) => error.fmt(formatter),
            Self::Cancelled => formatter.write_str("Thumbnail extraction was cancelled"),
            Self::Stopped => formatter.write_str("Thumbnail extraction stopped unexpectedly"),
            Self::IncompletePixels => {
                formatter.write_str("The thumbnail frame has incomplete RGBA pixels")
            }
            Self::Image(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for ThumbnailError {}
