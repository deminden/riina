//! Portable policy for the Interface > Window media-size controls.
use serde::{Deserialize, Serialize};

use crate::window_aspect::PixelSize;

mod engine_geometry;
mod profile_scale;
pub use engine_geometry::parse_engine_geometry;
pub use profile_scale::ProfileWindowScale;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResizeOption {
    FitScreen,
    VideoSize05,
    VideoSize10,
    VideoSize15,
    VideoSize20,
}

/// Manual Video-menu sizing commands, separate from the automatic open policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualSizeCommand {
    Half,
    Normal,
    Double,
    FitScreen,
    Bigger,
    Smaller,
}

impl ManualSizeCommand {
    pub const fn from_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::Half),
            1 => Some(Self::Normal),
            2 => Some(Self::Double),
            3 => Some(Self::FitScreen),
            4 => Some(Self::Bigger),
            5 => Some(Self::Smaller),
            _ => None,
        }
    }
}

impl ResizeOption {
    pub const ALL: [Self; 5] = [
        Self::FitScreen,
        Self::VideoSize05,
        Self::VideoSize10,
        Self::VideoSize15,
        Self::VideoSize20,
    ];

    pub const fn from_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::FitScreen),
            1 => Some(Self::VideoSize05),
            2 => Some(Self::VideoSize10),
            3 => Some(Self::VideoSize15),
            4 => Some(Self::VideoSize20),
            _ => None,
        }
    }

    pub const fn index(self) -> i32 {
        match self {
            Self::FitScreen => 0,
            Self::VideoSize05 => 1,
            Self::VideoSize10 => 2,
            Self::VideoSize15 => 3,
            Self::VideoSize20 => 4,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::FitScreen => "Fit Screen",
            Self::VideoSize05 => "0.5x Video Size",
            Self::VideoSize10 => "1x Video Size",
            Self::VideoSize15 => "1.5x Video Size",
            Self::VideoSize20 => "2x Video Size",
        }
    }

    const fn factor(self) -> Option<f64> {
        match self {
            Self::FitScreen => None,
            Self::VideoSize05 => Some(0.5),
            Self::VideoSize10 => Some(1.0),
            Self::VideoSize15 => Some(1.5),
            Self::VideoSize20 => Some(2.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResizeTiming {
    Always,
    WhenOpenedManually,
    Never,
}

impl ResizeTiming {
    pub const ALL: [Self; 3] = [Self::Always, Self::WhenOpenedManually, Self::Never];

    pub const fn from_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::Always),
            1 => Some(Self::WhenOpenedManually),
            2 => Some(Self::Never),
            _ => None,
        }
    }

    pub const fn index(self) -> i32 {
        match self {
            Self::Always => 0,
            Self::WhenOpenedManually => 1,
            Self::Never => 2,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Always => "Always when playing a new file",
            Self::WhenOpenedManually => "When media is opened manually",
            Self::Never => "Do not resize",
        }
    }

    pub const fn applies_to(self, manually_opened: bool) -> bool {
        match self {
            Self::Always => true,
            Self::WhenOpenedManually => manually_opened,
            Self::Never => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub option: ResizeOption,
    pub timing: ResizeTiming,
    pub use_physical_resolution: bool,
    pub initial_geometry: InitialGeometry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GeometryUnit {
    #[default]
    Points,
    ScreenPercent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SizeAxis {
    #[default]
    Width,
    Height,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HorizontalAnchor {
    #[default]
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VerticalAnchor {
    Bottom,
    #[default]
    Top,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InitialSize {
    pub axis: SizeAxis,
    pub value: u32,
    pub unit: GeometryUnit,
}

impl Default for InitialSize {
    fn default() -> Self {
        Self {
            axis: SizeAxis::Width,
            value: 1280,
            unit: GeometryUnit::Points,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InitialPosition {
    pub horizontal_anchor: HorizontalAnchor,
    pub horizontal_offset: u32,
    pub horizontal_unit: GeometryUnit,
    pub vertical_anchor: VerticalAnchor,
    pub vertical_offset: u32,
    pub vertical_unit: GeometryUnit,
}

impl Default for InitialPosition {
    fn default() -> Self {
        Self {
            horizontal_anchor: HorizontalAnchor::Left,
            horizontal_offset: 20,
            horizontal_unit: GeometryUnit::Points,
            vertical_anchor: VerticalAnchor::Top,
            vertical_offset: 20,
            vertical_unit: GeometryUnit::Points,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct InitialGeometry {
    pub size: Option<InitialSize>,
    pub position: Option<InitialPosition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub size: PixelSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub size: PixelSize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            option: ResizeOption::VideoSize10,
            timing: ResizeTiming::WhenOpenedManually,
            use_physical_resolution: true,
            initial_geometry: InitialGeometry::default(),
        }
    }
}

/// Apply the optional initial geometry to a video-sized client area.
/// Percent sizes use the full work area. A platform may limit the client more
/// tightly so the decorated frame stays inside that area.
pub fn initial_placement(
    base_size: PixelSize,
    aspect: f64,
    display_scale: f64,
    screen: ScreenRect,
    minimum: PixelSize,
    client_limit: Option<PixelSize>,
    geometry: InitialGeometry,
) -> Option<Placement> {
    let size = initial_content_size(
        base_size,
        aspect,
        display_scale,
        Some(screen.size),
        minimum,
        client_limit,
        geometry.size,
    )?;
    let (x, y) = if let Some(position) = geometry.position {
        initial_screen_position(size, display_scale, screen, position)?
    } else {
        (
            coordinate(screen.x, screen.size.width.saturating_sub(size.width) / 2),
            coordinate(screen.y, screen.size.height.saturating_sub(size.height) / 2),
        )
    };
    Some(Placement { x, y, size })
}

/// Anchor a measured frame within the selected screen's work area.
pub fn initial_screen_position(
    frame: PixelSize,
    display_scale: f64,
    screen: ScreenRect,
    position: InitialPosition,
) -> Option<(i32, i32)> {
    // IINA's vertical offsets use a bottom-left origin. Translate that edge
    // into the upper-left coordinate system used at the platform boundary.
    let x = edge_offset(
        position.horizontal_offset,
        position.horizontal_unit,
        position.horizontal_anchor == HorizontalAnchor::Right,
        screen.size.width,
        frame.width,
        display_scale,
    )?;
    let y = edge_offset(
        position.vertical_offset,
        position.vertical_unit,
        position.vertical_anchor == VerticalAnchor::Bottom,
        screen.size.height,
        frame.height,
        display_scale,
    )?;
    Some((coordinate(screen.x, x), coordinate(screen.y, y)))
}

fn coordinate(origin: i32, offset: u32) -> i32 {
    origin.saturating_add(i32::try_from(offset).unwrap_or(i32::MAX))
}

fn edge_offset(
    value: u32,
    unit: GeometryUnit,
    far_edge: bool,
    extent: u32,
    frame: u32,
    scale: f64,
) -> Option<u32> {
    if unit == GeometryUnit::ScreenPercent && value > 100 {
        return None;
    }
    let offset = geometry_offset(value, unit, extent, scale);
    let position = match (far_edge, unit) {
        (false, GeometryUnit::Points) => offset,
        (true, GeometryUnit::Points) => extent.saturating_sub(offset).saturating_sub(frame),
        (false, GeometryUnit::ScreenPercent) => offset.saturating_sub(frame / 2),
        (true, GeometryUnit::ScreenPercent) => {
            extent.saturating_sub(offset).saturating_sub(frame / 2)
        }
    };
    Some(position.min(extent.saturating_sub(frame)))
}

/// Resolve the initial client size even when the desktop has yet to assign an output.
pub fn initial_content_size(
    base_size: PixelSize,
    aspect: f64,
    display_scale: f64,
    screen: Option<PixelSize>,
    minimum: PixelSize,
    client_limit: Option<PixelSize>,
    initial: Option<InitialSize>,
) -> Option<PixelSize> {
    if !base_size.valid()
        || screen.is_some_and(|screen| !screen.valid())
        || client_limit.is_some_and(|limit| !limit.valid())
        || !minimum.valid()
        || !crate::window_aspect::valid_aspect(aspect)
        || !display_scale.is_finite()
        || display_scale <= 0.0
    {
        return None;
    }

    let mut width = f64::from(base_size.width);
    if let Some(initial) = initial {
        if (initial.unit == GeometryUnit::Points && initial.value == 0)
            || (initial.unit == GeometryUnit::ScreenPercent && initial.value > 100)
        {
            return None;
        }
        let requested = match (initial.unit, screen) {
            (GeometryUnit::Points, _) => f64::from(initial.value) * display_scale,
            (GeometryUnit::ScreenPercent, Some(screen)) => {
                let span = match initial.axis {
                    SizeAxis::Width => screen.width,
                    SizeAxis::Height => screen.height,
                };
                f64::from(span) * f64::from(initial.value) / 100.0
            }
            // Until the desktop reports its output, the video size is usable.
            (GeometryUnit::ScreenPercent, None) => {
                return match client_limit {
                    Some(limit) => {
                        crate::window_aspect::bounded_size(base_size, aspect, minimum, Some(limit))
                    }
                    None => Some(base_size),
                };
            }
        };
        let requested = f64::from(pixels(requested));
        width = match initial.axis {
            SizeAxis::Width => requested,
            SizeAxis::Height => f64::from(pixels(requested * aspect)),
        };
    }

    let maximum = match (screen, client_limit) {
        (Some(screen), Some(limit)) => Some(PixelSize {
            width: screen.width.min(limit.width),
            height: screen.height.min(limit.height),
        }),
        _ => client_limit.or(screen),
    };
    let mut size = size_at_aspect(width, aspect, maximum);
    let min_scale = (f64::from(minimum.width) / f64::from(size.width))
        .max(f64::from(minimum.height) / f64::from(size.height));
    if min_scale > 1.0 {
        size = size_at_aspect(f64::from(size.width) * min_scale, aspect, maximum);
    }
    crate::window_aspect::bounded_size(size, aspect, minimum, maximum)
}

/// Keep a resized window inside its monitor while preserving its intended position.
pub fn clamp_position(x: i32, y: i32, size: PixelSize, screen: ScreenRect) -> (i32, i32) {
    fn clamp_axis(position: i32, origin: i32, extent: u32, window_extent: u32) -> i32 {
        let low = i64::from(origin);
        let high = low + i64::from(extent.saturating_sub(window_extent));
        i32::try_from(i64::from(position).clamp(low, high)).unwrap_or(origin)
    }

    (
        clamp_axis(x, screen.x, screen.size.width, size.width),
        clamp_axis(y, screen.y, screen.size.height, size.height),
    )
}

/// Clamp a window frame inside a monitor's work area with an inset margin.
/// Coordinates and dimensions are physical pixels.
pub fn clamp_position_with_margin(
    x: i32,
    y: i32,
    size: PixelSize,
    screen: ScreenRect,
    margin: u32,
) -> (i32, i32) {
    let inset_x = margin.min(screen.size.width.saturating_sub(1) / 2);
    let inset_y = margin.min(screen.size.height.saturating_sub(1) / 2);
    let bounds = ScreenRect {
        x: screen
            .x
            .saturating_add(i32::try_from(inset_x).unwrap_or(i32::MAX)),
        y: screen
            .y
            .saturating_add(i32::try_from(inset_y).unwrap_or(i32::MAX)),
        size: PixelSize {
            width: screen.size.width.saturating_sub(inset_x.saturating_mul(2)),
            height: screen.size.height.saturating_sub(inset_y.saturating_mul(2)),
        },
    };
    clamp_position(x, y, size, bounds)
}

/// Center an auxiliary window over its owner, then keep it inside the monitor's
/// usable bounds. Coordinates and dimensions are physical pixels.
pub fn centered_window_position(
    owner: ScreenRect,
    window_size: PixelSize,
    usable_bounds: ScreenRect,
) -> (i32, i32) {
    let centered = |origin: i32, owner_extent: u32, window_extent: u32| {
        let position = i64::from(origin) + (i64::from(owner_extent) - i64::from(window_extent)) / 2;
        i32::try_from(position).unwrap_or(if position < 0 { i32::MIN } else { i32::MAX })
    };
    clamp_position(
        centered(owner.x, owner.size.width, window_size.width),
        centered(owner.y, owner.size.height, window_size.height),
        window_size,
        usable_bounds,
    )
}

/// Fit an outer window frame to a monitor's usable area, preserve its ratio,
/// and center it. The margin is applied only when the frame needs to shrink.
pub fn centered_window_placement(
    frame_size: PixelSize,
    usable_bounds: ScreenRect,
    margin: u32,
) -> Option<Placement> {
    if !frame_size.valid() || !usable_bounds.size.valid() {
        return None;
    }
    let PixelSize {
        width: max_width,
        height: max_height,
    } = frame_limits(usable_bounds, margin);
    let size = if frame_size.width <= max_width && frame_size.height <= max_height {
        frame_size
    } else if u64::from(max_width) * u64::from(frame_size.height)
        <= u64::from(max_height) * u64::from(frame_size.width)
    {
        PixelSize {
            width: max_width,
            height: ((u64::from(frame_size.height) * u64::from(max_width))
                / u64::from(frame_size.width))
            .max(1) as u32,
        }
    } else {
        PixelSize {
            width: ((u64::from(frame_size.width) * u64::from(max_height))
                / u64::from(frame_size.height))
            .max(1) as u32,
            height: max_height,
        }
    };
    let (x, y) = centered_window_position(usable_bounds, size, usable_bounds);
    Some(Placement { x, y, size })
}

/// Fit an auxiliary interface without treating its width and height as a video
/// aspect ratio. A short work area should not also narrow its controls.
pub fn centered_auxiliary_placement(
    frame_size: PixelSize,
    usable_bounds: ScreenRect,
    margin: u32,
) -> Option<Placement> {
    if !frame_size.valid() || !usable_bounds.size.valid() {
        return None;
    }
    let maximum = frame_limits(usable_bounds, margin);
    let size = PixelSize {
        width: frame_size.width.min(maximum.width),
        height: frame_size.height.min(maximum.height),
    };
    let (x, y) = centered_window_position(usable_bounds, size, usable_bounds);
    Some(Placement { x, y, size })
}

fn frame_limits(bounds: ScreenRect, margin: u32) -> PixelSize {
    let inset = margin.saturating_mul(2);
    PixelSize {
        width: bounds.size.width.saturating_sub(inset).max(1),
        height: bounds.size.height.saturating_sub(inset).max(1),
    }
}

fn geometry_offset(value: u32, unit: GeometryUnit, screen_span: u32, scale: f64) -> u32 {
    let offset = match unit {
        GeometryUnit::Points => f64::from(value) * scale,
        GeometryUnit::ScreenPercent => f64::from(screen_span) * f64::from(value) / 100.0,
    };
    // Positions can touch the work-area edge; dimensions have a one-pixel minimum.
    offset.round() as u32
}

/// Derive a centered physical window size while retaining the displayed pixel ratio.
/// The caller supplies the monitor's usable bounds and the window's physical minimum.
pub fn target_size(
    video_width: f64,
    video_height: f64,
    rotation: Option<i64>,
    display_scale: f64,
    settings: Settings,
    maximum: Option<PixelSize>,
    minimum: PixelSize,
) -> Option<PixelSize> {
    if !video_width.is_finite()
        || !video_height.is_finite()
        || video_width <= 0.0
        || video_height <= 0.0
        || !display_scale.is_finite()
        || display_scale <= 0.0
    {
        return None;
    }
    let (width, height) = if rotation.is_some_and(|value| value.rem_euclid(180) == 90) {
        (video_height, video_width)
    } else {
        (video_width, video_height)
    };
    let scale = if settings.use_physical_resolution {
        1.0
    } else {
        display_scale
    };
    let width = width * scale;
    let height = height * scale;
    let aspect = width / height;
    let requested_scale = settings.option.factor().unwrap_or(1.0);
    let mut target = PixelSize {
        width: pixels(width * requested_scale),
        height: pixels(height * requested_scale),
    };

    let maximum = maximum.filter(|size| size.valid());
    if let Some(maximum) = maximum {
        let limit = (f64::from(maximum.width) / f64::from(target.width))
            .min(f64::from(maximum.height) / f64::from(target.height))
            .min(if settings.option == ResizeOption::FitScreen {
                1.0
            } else {
                f64::INFINITY
            });
        if limit < 1.0 {
            target = size_at_aspect(f64::from(target.width) * limit, aspect, Some(maximum));
        }
    } else {
        target = size_at_aspect(f64::from(target.width), aspect, None);
    }
    let min_width = f64::from(minimum.width) / f64::from(target.width);
    let min_height = f64::from(minimum.height) / f64::from(target.height);
    let grow = min_width.max(min_height);
    if grow > 1.0 {
        target = size_at_aspect(f64::from(target.width) * grow, aspect, maximum);
    }
    crate::window_aspect::bounded_size(target, aspect, minimum, maximum)
}

/// Current video and window measurements used by a manual resize command.
pub struct ManualSizeContext {
    pub current: PixelSize,
    pub video_width: f64,
    pub video_height: f64,
    pub rotation: Option<i64>,
    pub display_scale: f64,
    pub use_physical_resolution: bool,
    pub maximum: Option<PixelSize>,
    pub minimum: PixelSize,
}

impl ManualSizeContext {
    fn video_size(&self) -> Option<(f64, f64)> {
        if !self.video_width.is_finite()
            || !self.video_height.is_finite()
            || self.video_width <= 0.0
            || self.video_height <= 0.0
        {
            return None;
        }
        if self
            .rotation
            .is_some_and(|value| value.rem_euclid(180) == 90)
        {
            Some((self.video_height, self.video_width))
        } else {
            Some((self.video_width, self.video_height))
        }
    }
}

/// Calculate a user-invoked Video-menu resize without changing the automatic
/// sizing preference. Sizes use physical pixels; `display_scale` converts
/// IINA's 25-point Bigger/Smaller increment on the current display.
pub fn manual_size_target(
    command: ManualSizeCommand,
    context: ManualSizeContext,
) -> Option<PixelSize> {
    let video = context.video_size();
    let ManualSizeContext {
        current,
        display_scale,
        use_physical_resolution,
        maximum,
        minimum,
        ..
    } = context;
    if !current.valid() || !display_scale.is_finite() || display_scale <= 0.0 {
        return None;
    }

    if command == ManualSizeCommand::FitScreen {
        return fit_screen(current, maximum);
    }
    let (width, height) = video?;
    let scale = if use_physical_resolution {
        1.0
    } else {
        display_scale
    };
    let aspect = width / height;

    if matches!(
        command,
        ManualSizeCommand::Bigger | ManualSizeCommand::Smaller
    ) {
        let direction = if command == ManualSizeCommand::Bigger {
            1.0
        } else {
            -1.0
        };
        let requested_width =
            (f64::from(current.width) + direction * 25.0 * display_scale).max(1.0);
        return Some(satisfy_minimum(
            size_at_aspect(requested_width, aspect, None),
            aspect,
            minimum,
        ));
    }

    let command_scale = match command {
        ManualSizeCommand::Half => 0.5,
        ManualSizeCommand::Normal => 1.0,
        ManualSizeCommand::Double => 2.0,
        ManualSizeCommand::FitScreen | ManualSizeCommand::Bigger | ManualSizeCommand::Smaller => {
            return None;
        }
    };
    absolute_size_target(&context, width * scale * command_scale, aspect)
}

/// Apply a live engine scale using the same display and work area as the Video menu.
pub fn engine_window_scale_target(context: &ManualSizeContext, factor: f64) -> Option<PixelSize> {
    let (width, height) = context.video_size()?;
    if !context.current.valid()
        || !context.display_scale.is_finite()
        || context.display_scale <= 0.0
        || !(0.001..=100.0).contains(&factor)
    {
        return None;
    }
    let scale = if context.use_physical_resolution {
        1.0
    } else {
        context.display_scale
    };
    absolute_size_target(context, width * scale * factor, width / height)
}

fn absolute_size_target(context: &ManualSizeContext, width: f64, aspect: f64) -> Option<PixelSize> {
    let requested = size_at_aspect(width, aspect, None);
    let maximum = context.maximum;
    let target = if maximum
        .is_some_and(|bounds| requested.width > bounds.width || requested.height > bounds.height)
    {
        fit_screen(context.current, maximum)?
    } else {
        satisfy_minimum(requested, aspect, context.minimum)
    };
    target.valid().then_some(target)
}

fn fit_screen(current: PixelSize, maximum: Option<PixelSize>) -> Option<PixelSize> {
    let maximum = maximum.filter(|size| size.valid())?;
    let scale = (f64::from(maximum.width) / f64::from(current.width))
        .min(f64::from(maximum.height) / f64::from(current.height))
        .min(1.0);
    Some(PixelSize {
        width: pixels(f64::from(current.width) * scale),
        height: pixels(f64::from(current.height) * scale),
    })
}

fn satisfy_minimum(size: PixelSize, aspect: f64, minimum: PixelSize) -> PixelSize {
    if !minimum.valid() {
        return size;
    }
    let scale = (f64::from(minimum.width) / f64::from(size.width))
        .max(f64::from(minimum.height) / f64::from(size.height))
        .max(1.0);
    size_at_aspect(f64::from(size.width) * scale, aspect, None)
}

fn size_at_aspect(width: f64, aspect: f64, maximum: Option<PixelSize>) -> PixelSize {
    let mut width = width.max(1.0);
    let mut height = width / aspect;
    if let Some(maximum) = maximum.filter(|size| size.valid()) {
        let scale = (f64::from(maximum.width) / width)
            .min(f64::from(maximum.height) / height)
            .min(1.0);
        width *= scale;
        height *= scale;
    }
    PixelSize {
        width: pixels(width),
        height: pixels(height),
    }
}

fn pixels(value: f64) -> u32 {
    value.round().clamp(1.0, f64::from(u32::MAX)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(option: ResizeOption, timing: ResizeTiming, physical: bool) -> Settings {
        Settings {
            option,
            timing,
            use_physical_resolution: physical,
            initial_geometry: InitialGeometry::default(),
        }
    }

    #[test]
    fn defaults_and_interface_choices_match_iina() {
        let defaults = Settings::default();
        assert_eq!(defaults.option, ResizeOption::VideoSize10);
        assert_eq!(defaults.timing, ResizeTiming::WhenOpenedManually);
        assert!(defaults.use_physical_resolution);
        assert_eq!(
            ResizeOption::ALL.map(ResizeOption::label),
            [
                "Fit Screen",
                "0.5x Video Size",
                "1x Video Size",
                "1.5x Video Size",
                "2x Video Size"
            ]
        );
        assert_eq!(
            ResizeTiming::ALL.map(ResizeTiming::label),
            [
                "Always when playing a new file",
                "When media is opened manually",
                "Do not resize"
            ]
        );
    }

    #[test]
    fn initial_size_resolves_video_and_points_without_an_assigned_output() {
        let video = PixelSize {
            width: 640,
            height: 360,
        };
        let minimum = PixelSize {
            width: 570,
            height: 240,
        };
        let points = InitialSize {
            axis: SizeAxis::Height,
            value: 250,
            unit: GeometryUnit::Points,
        };
        let percent = InitialSize {
            axis: SizeAxis::Width,
            value: 50,
            unit: GeometryUnit::ScreenPercent,
        };
        let size = |screen, geometry| {
            initial_content_size(video, 16.0 / 9.0, 2.0, screen, minimum, None, geometry)
        };

        assert_eq!(size(None, None), Some(video));
        assert_eq!(
            size(None, Some(points)),
            Some(PixelSize {
                width: 889,
                height: 500,
            })
        );
        assert_eq!(size(None, Some(percent)), Some(video));
        assert_eq!(
            size(
                Some(PixelSize {
                    width: 1920,
                    height: 1080,
                }),
                Some(percent),
            ),
            Some(PixelSize {
                width: 960,
                height: 540,
            })
        );
    }

    #[test]
    fn video_size_modes_scale_physical_bounds_and_rotation() {
        let target = |option, scale, physical, rotation| {
            target_size(
                1920.0,
                1080.0,
                rotation,
                scale,
                settings(option, ResizeTiming::Always, physical),
                None,
                PixelSize {
                    width: 1,
                    height: 1,
                },
            )
            .unwrap()
        };
        assert_eq!(
            target(ResizeOption::VideoSize10, 1.0, true, None),
            PixelSize {
                width: 1920,
                height: 1080
            }
        );
        assert_eq!(
            target(ResizeOption::VideoSize05, 1.0, true, None),
            PixelSize {
                width: 960,
                height: 540
            }
        );
        assert_eq!(
            target(ResizeOption::VideoSize15, 1.0, true, None),
            PixelSize {
                width: 2880,
                height: 1620
            }
        );
        assert_eq!(
            target(ResizeOption::VideoSize20, 1.0, true, None),
            PixelSize {
                width: 3840,
                height: 2160
            }
        );
        assert_eq!(
            target(ResizeOption::VideoSize10, 2.0, false, None),
            PixelSize {
                width: 3840,
                height: 2160
            }
        );
        assert_eq!(
            target(ResizeOption::VideoSize10, 1.0, true, Some(90)),
            PixelSize {
                width: 1080,
                height: 1920
            }
        );
    }

    #[test]
    fn fit_screen_only_shrinks_and_preserves_ratio_and_minimum_size() {
        let settings = settings(ResizeOption::FitScreen, ResizeTiming::Always, true);
        assert_eq!(
            target_size(
                1920.0,
                1080.0,
                None,
                1.0,
                settings,
                Some(PixelSize {
                    width: 1280,
                    height: 720
                }),
                PixelSize {
                    width: 520,
                    height: 300
                },
            ),
            Some(PixelSize {
                width: 1280,
                height: 720
            })
        );
        assert_eq!(
            target_size(
                320.0,
                180.0,
                None,
                1.0,
                settings,
                Some(PixelSize {
                    width: 1280,
                    height: 720
                }),
                PixelSize {
                    width: 520,
                    height: 300
                },
            ),
            Some(PixelSize {
                width: 533,
                height: 300
            })
        );
    }

    #[test]
    fn resize_timing_preserves_manual_open_semantics() {
        assert!(ResizeTiming::Always.applies_to(false));
        assert!(ResizeTiming::WhenOpenedManually.applies_to(true));
        assert!(!ResizeTiming::WhenOpenedManually.applies_to(false));
        assert!(!ResizeTiming::Never.applies_to(true));
    }

    #[test]
    fn fit_sized_window_centers_against_full_monitor_bounds() {
        let placement = initial_placement(
            PixelSize {
                width: 1152,
                height: 648,
            },
            16.0 / 9.0,
            1.0,
            ScreenRect {
                x: 0,
                y: 0,
                size: PixelSize {
                    width: 1280,
                    height: 720,
                },
            },
            PixelSize {
                width: 520,
                height: 300,
            },
            None,
            InitialGeometry::default(),
        )
        .unwrap();

        assert_eq!((placement.x, placement.y), (64, 36));
    }

    #[test]
    fn initial_geometry_reserves_chrome_without_reducing_the_percentage_basis() {
        let screen = ScreenRect {
            x: -2800,
            y: 30,
            size: PixelSize {
                width: 2800,
                height: 1500,
            },
        };
        let client_limit = PixelSize {
            width: 2800,
            height: 1420,
        };
        let place = |value| {
            initial_placement(
                PixelSize {
                    width: 960,
                    height: 540,
                },
                16.0 / 9.0,
                2.0,
                screen,
                PixelSize {
                    width: 570,
                    height: 240,
                },
                Some(client_limit),
                InitialGeometry {
                    size: Some(InitialSize {
                        axis: SizeAxis::Height,
                        value,
                        unit: GeometryUnit::ScreenPercent,
                    }),
                    position: None,
                },
            )
            .unwrap()
        };

        assert_eq!(
            place(50).size,
            PixelSize {
                width: 1333,
                height: 750
            }
        );
        let largest = place(100).size;
        assert_eq!(
            largest,
            PixelSize {
                width: 2524,
                height: 1420
            }
        );
        let frame = PixelSize {
            height: largest.height + 80,
            ..largest
        };
        assert_eq!(centered_window_position(screen, frame, screen), (-2662, 30));
    }

    #[test]
    fn initial_geometry_scales_points_and_centers_a_size_only_override() {
        let placement = initial_placement(
            PixelSize {
                width: 960,
                height: 540,
            },
            16.0 / 9.0,
            2.0,
            ScreenRect {
                x: 100,
                y: 50,
                size: PixelSize {
                    width: 2000,
                    height: 1200,
                },
            },
            PixelSize {
                width: 520,
                height: 300,
            },
            None,
            InitialGeometry {
                size: Some(InitialSize {
                    axis: SizeAxis::Width,
                    value: 800,
                    unit: GeometryUnit::Points,
                }),
                position: None,
            },
        )
        .unwrap();
        assert_eq!(
            placement.size,
            PixelSize {
                width: 1600,
                height: 900
            }
        );
        assert_eq!((placement.x, placement.y), (300, 200));
    }

    #[test]
    fn initial_geometry_positions_from_screen_edges_and_percent_centers() {
        let base = PixelSize {
            width: 800,
            height: 450,
        };
        let screen = ScreenRect {
            x: -1920,
            y: 40,
            size: PixelSize {
                width: 1920,
                height: 1080,
            },
        };
        let point_position = initial_placement(
            base,
            16.0 / 9.0,
            1.0,
            screen,
            PixelSize {
                width: 520,
                height: 300,
            },
            None,
            InitialGeometry {
                size: None,
                position: Some(InitialPosition {
                    horizontal_anchor: HorizontalAnchor::Right,
                    horizontal_offset: 24,
                    horizontal_unit: GeometryUnit::Points,
                    vertical_anchor: VerticalAnchor::Bottom,
                    vertical_offset: 30,
                    vertical_unit: GeometryUnit::Points,
                }),
            },
        )
        .unwrap();
        // The right anchor is 24 points inward from the physical screen edge.
        assert_eq!((point_position.x, point_position.y), (-824, 640));

        let percent_position = initial_placement(
            base,
            16.0 / 9.0,
            1.0,
            screen,
            PixelSize {
                width: 520,
                height: 300,
            },
            None,
            InitialGeometry {
                size: None,
                position: Some(InitialPosition {
                    horizontal_anchor: HorizontalAnchor::Left,
                    horizontal_offset: 50,
                    horizontal_unit: GeometryUnit::ScreenPercent,
                    vertical_anchor: VerticalAnchor::Top,
                    vertical_offset: 50,
                    vertical_unit: GeometryUnit::ScreenPercent,
                }),
            },
        )
        .unwrap();
        assert_eq!((percent_position.x, percent_position.y), (-1360, 355));
    }

    #[test]
    fn initial_geometry_clamps_large_point_offsets_inside_negative_origin_display() {
        let placement = initial_placement(
            PixelSize {
                width: 800,
                height: 450,
            },
            16.0 / 9.0,
            1.0,
            ScreenRect {
                x: -1920,
                y: -200,
                size: PixelSize {
                    width: 1920,
                    height: 1080,
                },
            },
            PixelSize {
                width: 520,
                height: 300,
            },
            None,
            InitialGeometry {
                size: None,
                position: Some(InitialPosition {
                    horizontal_anchor: HorizontalAnchor::Left,
                    horizontal_offset: 5000,
                    horizontal_unit: GeometryUnit::Points,
                    vertical_anchor: VerticalAnchor::Top,
                    vertical_offset: 5000,
                    vertical_unit: GeometryUnit::Points,
                }),
            },
        )
        .unwrap();

        assert_eq!((placement.x, placement.y), (-800, 430));
    }

    #[test]
    fn resized_window_position_is_clamped_to_monitor_bounds() {
        let screen = ScreenRect {
            x: -1920,
            y: 40,
            size: PixelSize {
                width: 1920,
                height: 1080,
            },
        };
        let size = PixelSize {
            width: 800,
            height: 450,
        };

        assert_eq!(clamp_position(-4000, -1000, size, screen), (-1920, 40));
        assert_eq!(clamp_position(1000, 2000, size, screen), (-800, 670));
    }

    #[test]
    fn resized_window_keeps_a_dpi_scaled_safe_inset_from_work_area_edges() {
        let screen = ScreenRect {
            x: -1920,
            y: 40,
            size: PixelSize {
                width: 1920,
                height: 1000,
            },
        };
        let size = PixelSize {
            width: 800,
            height: 450,
        };

        assert_eq!(
            clamp_position_with_margin(-4000, -1000, size, screen, 24),
            (-1896, 64)
        );
        assert_eq!(
            clamp_position_with_margin(1000, 2000, size, screen, 24),
            (-824, 566)
        );
    }

    #[test]
    fn oversized_first_show_frame_is_fitted_and_centered_inside_work_area() {
        let work_area = ScreenRect {
            x: 0,
            y: 0,
            size: PixelSize {
                width: 1280,
                height: 672,
            },
        };
        let placement = centered_window_placement(
            PixelSize {
                width: 1280,
                height: 720,
            },
            work_area,
            24,
        )
        .unwrap();

        assert_eq!(
            placement.size,
            PixelSize {
                width: 1109,
                height: 624
            }
        );
        assert_eq!((placement.x, placement.y), (85, 24));
        assert!(placement.x >= work_area.x);
        assert!(placement.y >= work_area.y);
        assert!(placement.x as u32 + placement.size.width <= work_area.size.width);
        assert!(placement.y as u32 + placement.size.height <= work_area.size.height);
    }

    #[test]
    fn fitted_frame_keeps_negative_origin_and_does_not_resize_a_small_window() {
        let work_area = ScreenRect {
            x: -1920,
            y: 40,
            size: PixelSize {
                width: 1920,
                height: 1000,
            },
        };
        let placement = centered_window_placement(
            PixelSize {
                width: 800,
                height: 450,
            },
            work_area,
            24,
        )
        .unwrap();

        assert_eq!(
            placement.size,
            PixelSize {
                width: 800,
                height: 450
            }
        );
        assert_eq!((placement.x, placement.y), (-1360, 315));
    }

    #[test]
    fn auxiliary_fit_clamps_only_the_constrained_axis() {
        let bounds = ScreenRect {
            x: -1280,
            y: 40,
            size: PixelSize {
                width: 1280,
                height: 672,
            },
        };
        for (requested, expected) in [
            ((600, 680), (600, 624)),
            ((1400, 480), (1232, 480)),
            ((1400, 800), (1232, 624)),
            ((600, 480), (600, 480)),
        ] {
            let placement = centered_auxiliary_placement(
                PixelSize {
                    width: requested.0,
                    height: requested.1,
                },
                bounds,
                24,
            )
            .unwrap();
            assert_eq!(
                placement.size,
                PixelSize {
                    width: expected.0,
                    height: expected.1
                }
            );
            assert_eq!(
                (placement.x, placement.y),
                (
                    -1280 + (1280 - expected.0 as i32) / 2,
                    40 + (672 - expected.1 as i32) / 2
                )
            );
        }
        // Video windows still preserve their aspect ratio on the same display.
        assert_ne!(
            centered_window_placement(
                PixelSize {
                    width: 600,
                    height: 680
                },
                bounds,
                24
            )
            .unwrap()
            .size
            .width,
            600
        );
    }

    #[test]
    fn auxiliary_fit_rejects_invalid_frames_and_bounds_and_bounds_extreme_margins() {
        let bounds = ScreenRect {
            x: -10,
            y: -20,
            size: PixelSize {
                width: 10,
                height: 20,
            },
        };
        let valid = PixelSize {
            width: 600,
            height: 480,
        };
        for invalid in [
            PixelSize {
                width: 0,
                height: 480,
            },
            PixelSize {
                width: 600,
                height: 0,
            },
        ] {
            assert!(centered_auxiliary_placement(invalid, bounds, 24).is_none());
            assert!(
                centered_auxiliary_placement(
                    valid,
                    ScreenRect {
                        size: invalid,
                        ..bounds
                    },
                    24
                )
                .is_none()
            );
        }
        let tiny = centered_auxiliary_placement(valid, bounds, u32::MAX).unwrap();
        assert_eq!(
            tiny.size,
            PixelSize {
                width: 1,
                height: 1
            }
        );
        assert!((-10..0).contains(&tiny.x));
        assert!((-20..0).contains(&tiny.y));
    }

    #[test]
    fn auxiliary_windows_center_over_owner_and_stay_in_work_area() {
        let work_area = ScreenRect {
            x: -1920,
            y: 40,
            size: PixelSize {
                width: 1920,
                height: 1040,
            },
        };
        let auxiliary = PixelSize {
            width: 500,
            height: 300,
        };
        let owner = ScreenRect {
            x: -1800,
            y: 100,
            size: PixelSize {
                width: 900,
                height: 800,
            },
        };
        assert_eq!(
            centered_window_position(owner, auxiliary, work_area),
            (-1600, 350)
        );

        let offscreen_owner = ScreenRect {
            x: -4000,
            y: -1000,
            size: PixelSize {
                width: 700,
                height: 500,
            },
        };
        assert_eq!(
            centered_window_position(offscreen_owner, auxiliary, work_area),
            (-1920, 40)
        );
    }

    #[test]
    fn initial_geometry_rejects_invalid_percentages_and_keeps_aspect_within_screen() {
        let screen = ScreenRect {
            x: 0,
            y: 0,
            size: PixelSize {
                width: 1280,
                height: 720,
            },
        };
        let minimum = PixelSize {
            width: 520,
            height: 300,
        };
        let oversized = initial_placement(
            PixelSize {
                width: 640,
                height: 360,
            },
            16.0 / 9.0,
            1.0,
            screen,
            minimum,
            None,
            InitialGeometry {
                size: Some(InitialSize {
                    axis: SizeAxis::Height,
                    value: 100,
                    unit: GeometryUnit::ScreenPercent,
                }),
                position: None,
            },
        )
        .unwrap();
        assert_eq!(
            oversized.size,
            PixelSize {
                width: 1280,
                height: 720
            }
        );

        let invalid = InitialGeometry {
            size: Some(InitialSize {
                axis: SizeAxis::Width,
                value: 101,
                unit: GeometryUnit::ScreenPercent,
            }),
            position: None,
        };
        assert!(
            initial_placement(
                PixelSize {
                    width: 640,
                    height: 360,
                },
                16.0 / 9.0,
                1.0,
                screen,
                minimum,
                None,
                invalid,
            )
            .is_none()
        );
    }

    #[test]
    fn choices_round_trip_and_reject_out_of_range_indexes() {
        for (index, choice) in ResizeOption::ALL.into_iter().enumerate() {
            assert_eq!(ResizeOption::from_index(index as i32), Some(choice));
            assert_eq!(choice.index(), index as i32);
        }
        for (index, choice) in ResizeTiming::ALL.into_iter().enumerate() {
            assert_eq!(ResizeTiming::from_index(index as i32), Some(choice));
            assert_eq!(choice.index(), index as i32);
        }
        assert_eq!(ResizeOption::from_index(-1), None);
        assert_eq!(ResizeTiming::from_index(3), None);
    }
}
