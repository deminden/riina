//! Geometry for Now Playing clients that request different artwork sizes.

const MINIMUM_ARTWORK_SIDE: f64 = 768.0;

pub(in crate::platform) fn artwork_bounds([width, height]: [f64; 2]) -> Option<[f64; 2]> {
    if !valid_size([width, height]) {
        return None;
    }
    let scale = (MINIMUM_ARTWORK_SIDE / width.min(height)).max(1.0);
    Some([width * scale, height * scale])
}

pub(in crate::platform) fn center_crop(
    [width, height]: [f64; 2],
    [requested_width, requested_height]: [f64; 2],
) -> Option<[f64; 4]> {
    if !valid_size([width, height]) || !valid_size([requested_width, requested_height]) {
        return None;
    }
    let aspect = requested_width / requested_height;
    let crop_width = (height * aspect).max(1.0).min(width);
    let crop_height = (width / aspect).max(1.0).min(height);
    Some([
        (width - crop_width) / 2.0,
        (height - crop_height) / 2.0,
        crop_width,
        crop_height,
    ])
}

fn valid_size(size: [f64; 2]) -> bool {
    size.into_iter().all(|side| side.is_finite() && side > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_crop_centers_wide_and_portrait_artwork_for_any_panel_shape() {
        assert_eq!(
            center_crop([1200.0, 800.0], [100.0, 100.0]),
            Some([200.0, 0.0, 800.0, 800.0])
        );
        assert_eq!(
            center_crop([600.0, 1000.0], [300.0, 150.0]),
            Some([0.0, 350.0, 600.0, 300.0])
        );
        assert_eq!(
            center_crop([500.0, 500.0], [50.0, 50.0]),
            Some([0.0, 0.0, 500.0, 500.0])
        );
    }

    #[test]
    fn small_art_bounds_keep_the_source_aspect_and_bad_sizes_are_rejected() {
        assert_eq!(artwork_bounds([320.0, 240.0]), Some([1024.0, 768.0]));
        assert_eq!(artwork_bounds([1000.0, 800.0]), Some([1000.0, 800.0]));
        assert_eq!(artwork_bounds([0.0, 240.0]), None);
        assert_eq!(center_crop([600.0, 1000.0], [f64::NAN, 90.0]), None);
        assert_eq!(center_crop([600.0, 1000.0], [90.0, 0.0]), None);
    }
}
