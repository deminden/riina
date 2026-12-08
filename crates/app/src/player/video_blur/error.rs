//! Errors from the video-blur GL pass.

use std::fmt;

/// Why the video-blur pass could not be prepared or drawn.
#[derive(Debug)]
pub(crate) enum VideoBlurError {
    /// OpenGL refused to create an object; the text is the driver's.
    Gl(String),
    /// The blur texture could not be attached to its framebuffer.
    IncompleteFramebuffer,
    /// The shader program did not link; the text is the linker log.
    Link(String),
    /// A shader did not compile; the text is the compiler log.
    Compile(String),
}

impl fmt::Display for VideoBlurError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gl(message) => formatter.write_str(message),
            Self::IncompleteFramebuffer => {
                formatter.write_str("The video-blur framebuffer is incomplete")
            }
            Self::Link(log) => write!(formatter, "Could not link video-blur shader: {log}"),
            Self::Compile(log) => write!(formatter, "Could not compile video-blur shader: {log}"),
        }
    }
}

impl std::error::Error for VideoBlurError {}
