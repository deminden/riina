//! Read the engine's initial geometry using IINA's window-placement semantics.

use super::{
    GeometryUnit, HorizontalAnchor, InitialGeometry, InitialPosition, InitialSize, SizeAxis,
    VerticalAnchor,
};

/// Interpret the size and signed edge offsets that IINA accepts for its player.
pub fn parse_engine_geometry(value: &str) -> Option<InitialGeometry> {
    let (size, offsets) = value.split_at(value.find(['+', '-']).unwrap_or(value.len()));
    let size = parse_size(size)?;
    let position = if offsets.is_empty() {
        None
    } else {
        Some(parse_position(offsets)?)
    };
    Some(InitialGeometry { size, position })
}

fn parse_size(size: &str) -> Option<Option<InitialSize>> {
    let (width, height) = if let Some((width, height)) = size.split_once('x') {
        if height.is_empty() {
            return None;
        }
        (
            dimension(width, SizeAxis::Width)?,
            dimension(height, SizeAxis::Height)?,
        )
    } else {
        (dimension(size, SizeAxis::Width)?, None)
    };
    // IINA applies the width first and uses height when width is omitted or zero.
    Some(width.or(height))
}

fn dimension(text: &str, axis: SizeAxis) -> Option<Option<InitialSize>> {
    if matches!(text, "" | "0") {
        return Some(None);
    }
    let (value, unit) = measurement(text)?;
    Some(Some(InitialSize { axis, value, unit }))
}

fn parse_position(offsets: &str) -> Option<InitialPosition> {
    let (x_sign, offsets) = offsets.split_at(1);
    let (x, y) = offsets.split_at(offsets.find(['+', '-'])?);
    let (y_sign, y) = y.split_at(1);
    let (horizontal_offset, horizontal_unit) = measurement(x)?;
    let (vertical_offset, vertical_unit) = measurement(y)?;
    Some(InitialPosition {
        horizontal_anchor: if x_sign == "+" {
            HorizontalAnchor::Left
        } else {
            HorizontalAnchor::Right
        },
        horizontal_offset,
        horizontal_unit,
        vertical_anchor: if y_sign == "+" {
            VerticalAnchor::Bottom
        } else {
            VerticalAnchor::Top
        },
        vertical_offset,
        vertical_unit,
    })
}

fn measurement(text: &str) -> Option<(u32, GeometryUnit)> {
    let (number, unit) = text
        .strip_suffix('%')
        .map_or((text, GeometryUnit::Points), |number| {
            (number, GeometryUnit::ScreenPercent)
        });
    if !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value = number.parse().ok()?;
    (unit == GeometryUnit::Points || value <= 100).then_some((value, unit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        window_aspect::PixelSize,
        window_resize::{ScreenRect, initial_placement},
    };

    #[test]
    fn engine_geometry_uses_one_dimension_and_signed_screen_edges() {
        let geometry = parse_engine_geometry("40%x444-0-20").unwrap();
        let placement = initial_placement(
            PixelSize {
                width: 320,
                height: 180,
            },
            16.0 / 9.0,
            2.0,
            ScreenRect {
                x: -1600,
                y: 30,
                size: PixelSize {
                    width: 1600,
                    height: 900,
                },
            },
            PixelSize {
                width: 300,
                height: 120,
            },
            None,
            geometry,
        )
        .unwrap();
        assert_eq!(
            placement.size,
            PixelSize {
                width: 640,
                height: 360
            }
        );
        assert_eq!((placement.x, placement.y), (-640, 70));

        let height = parse_engine_geometry("0x20%+0%+50%").unwrap();
        assert_eq!(
            height.size,
            Some(InitialSize {
                axis: SizeAxis::Height,
                value: 20,
                unit: GeometryUnit::ScreenPercent
            })
        );
        let position = height.position.unwrap();
        assert_eq!(position.vertical_anchor, VerticalAnchor::Bottom);
        assert_eq!(position.horizontal_offset, 0);
        assert_eq!(
            parse_engine_geometry("0x0"),
            Some(InitialGeometry::default())
        );
        assert_eq!(parse_engine_geometry("+0+0").unwrap().size, None);
    }

    #[test]
    fn engine_geometry_rejects_malformed_and_non_reference_forms() {
        for value in [
            "50:50",
            "400+10",
            "400+10+-20",
            "400+10+20/2",
            "101%",
            "9999999999999",
            "20é",
        ] {
            assert_eq!(parse_engine_geometry(value), None, "{value}");
        }
    }
}
