//! Native presentation margins, independent of physical pixels and DPI.
use crate::crop_geometry::DisplayRect;

/// Convert observed output pixels to the full picture rectangle in viewport fractions.
/// Signed margins keep the source coordinates of parts outside the visible viewport.
pub fn observed_picture(
    (width, height): (u32, u32),
    (left, right): (i32, i32),
    (top, bottom): (i32, i32),
) -> Option<DisplayRect> {
    let (width, height) = (f64::from(width), f64::from(height));
    let (left, right) = (f64::from(left), f64::from(right));
    let (top, bottom) = (f64::from(top), f64::from(bottom));
    let picture_width = width - left - right;
    let picture_height = height - top - bottom;
    if width == 0.0 || height == 0.0 || picture_width <= 0.0 || picture_height <= 0.0 {
        return None;
    }
    Some(DisplayRect {
        x: left / width,
        y: top / height,
        width: picture_width / width,
        height: picture_height / height,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewportError;

impl std::fmt::Display for ViewportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Video viewport is outside the window")
    }
}

impl std::error::Error for ViewportError {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport([f64; 4]);

impl Viewport {
    pub fn new(size: (f64, f64), picture: DisplayRect) -> Result<Self, ViewportError> {
        if ![
            size.0,
            size.1,
            picture.x,
            picture.y,
            picture.width,
            picture.height,
        ]
        .into_iter()
        .all(f64::is_finite)
            || size.0 <= 0.0
            || size.1 <= 0.0
            || picture.x < 0.0
            || picture.y < 0.0
            || picture.width <= 0.0
            || picture.height <= 0.0
            || picture.x + picture.width > size.0
            || picture.y + picture.height > size.1
        {
            return Err(ViewportError);
        }
        Ok(Self([
            picture.x / size.0,
            (size.0 - picture.x - picture.width) / size.0,
            picture.y / size.1,
            (size.1 - picture.y - picture.height) / size.1,
        ]))
    }

    pub fn commands(viewport: Option<Self>) -> Vec<Vec<String>> {
        // Ratios refer to the complete output window, not the remaining area.
        ["left", "right", "top", "bottom"]
            .into_iter()
            .zip(viewport.map_or([0.0; 4], |value| value.0))
            .map(|(edge, ratio)| {
                vec![
                    "set".into(),
                    format!("video-margin-ratio-{edge}"),
                    ratio.to_string(),
                ]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observed_picture_keeps_cropped_source_coordinates() {
        assert_eq!(
            observed_picture((720, 200), (122, -193), (-31, -32)),
            Some(DisplayRect {
                x: 122.0 / 720.0,
                y: -31.0 / 200.0,
                width: 791.0 / 720.0,
                height: 263.0 / 200.0,
            })
        );
        assert!(observed_picture((0, 900), (0, 0), (0, 0)).is_none());
        assert!(observed_picture((640, 360), (320, 320), (0, 0)).is_none());
    }

    #[test]
    fn margins_use_full_window_and_reset_all_edges() {
        let picture = DisplayRect {
            x: 40.0,
            y: 20.0,
            width: 920.0,
            height: 492.0,
        };
        let viewport = Viewport::new((1000.0, 600.0), picture).unwrap();
        assert_eq!(viewport.0, [0.04, 0.04, 20.0 / 600.0, 88.0 / 600.0]);
        assert!(
            Viewport::commands(None)
                .iter()
                .all(|command| command[2] == "0")
        );
        assert!(Viewport::new((900.0, 600.0), picture).is_err());
        assert!(Viewport::new((f64::NAN, 600.0), picture).is_err());
    }
}
