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
    assert_eq!(
        centered_window_position(screen, frame, screen),
        ScreenPoint { x: -2662, y: 30 }
    );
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

    assert_eq!(
        clamp_position(ScreenPoint { x: -4000, y: -1000 }, size, screen),
        ScreenPoint { x: -1920, y: 40 }
    );
    assert_eq!(
        clamp_position(ScreenPoint { x: 1000, y: 2000 }, size, screen),
        ScreenPoint { x: -800, y: 670 }
    );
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
        clamp_position_with_margin(ScreenPoint { x: -4000, y: -1000 }, size, screen, 24),
        ScreenPoint { x: -1896, y: 64 }
    );
    assert_eq!(
        clamp_position_with_margin(ScreenPoint { x: 1000, y: 2000 }, size, screen, 24),
        ScreenPoint { x: -824, y: 566 }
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
        ScreenPoint { x: -1600, y: 350 }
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
        ScreenPoint { x: -1920, y: 40 }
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
