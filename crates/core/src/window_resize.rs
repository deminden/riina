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
mod tests;
