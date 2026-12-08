//! Keep the Interface > Window controls and shared resize policy in one mapping.
use super::model::{FieldReason, PreferenceSection, SectionError};
use crate::{PlayerWindow, PreferencesWindow};
use riina_core::Preferences;
use riina_core::window_resize::{
    GeometryUnit, HorizontalAnchor, InitialGeometry, InitialPosition, InitialSize, ResizeOption,
    ResizeTiming, Settings, SizeAxis, VerticalAnchor,
};

impl PreferenceSection for Settings {
    fn get(all: &Preferences) -> Self {
        all.window_resize
    }

    fn put(self, all: &mut Preferences) {
        all.window_resize = self;
    }

    fn read_window(window: &PreferencesWindow) -> Result<Self, SectionError> {
        from_preferences(window)
    }

    fn write_window(&self, window: &PreferencesWindow) {
        install_preferences(window, *self);
    }

    fn write_player(&self, app: &PlayerWindow) {
        install_player(app, *self);
    }
}

pub(crate) fn from_player(app: &PlayerWindow) -> Result<Settings, SectionError> {
    let player_preferences = app.player_preferences();
    Ok(Settings {
        option: ResizeOption::from_index(player_preferences.get_window_resize_option_index())
            .ok_or("Choose a valid window resize option")?,
        timing: ResizeTiming::from_index(player_preferences.get_window_resize_timing_index())
            .ok_or("Choose a valid window resize timing")?,
        use_physical_resolution: player_preferences.get_use_physical_resolution(),
        initial_geometry: geometry_from_player(app)?,
    })
}

pub(crate) fn from_preferences(window: &PreferencesWindow) -> Result<Settings, SectionError> {
    Ok(Settings {
        option: ResizeOption::from_index(window.get_window_resize_option_index())
            .ok_or("Choose a valid window resize option")?,
        timing: ResizeTiming::from_index(window.get_window_resize_timing_index())
            .ok_or("Choose a valid window resize timing")?,
        use_physical_resolution: window.get_use_physical_resolution(),
        initial_geometry: geometry_from_preferences(window)?,
    })
}

pub(crate) fn install_player(app: &PlayerWindow, settings: Settings) {
    let player_preferences = app.player_preferences();
    player_preferences.set_window_resize_option_index(settings.option.index());
    player_preferences.set_window_resize_timing_index(settings.timing.index());
    player_preferences.set_use_physical_resolution(settings.use_physical_resolution);
    player_preferences.set_initial_window_size_enabled(settings.initial_geometry.size.is_some());
    player_preferences
        .set_initial_window_position_enabled(settings.initial_geometry.position.is_some());
    if let Some(size) = settings.initial_geometry.size {
        player_preferences.set_initial_window_size_axis_index(match size.axis {
            SizeAxis::Width => 0,
            SizeAxis::Height => 1,
        });
        player_preferences.set_initial_window_size_value_text(size.value.to_string().into());
        player_preferences.set_initial_window_size_unit_index(unit_index(size.unit));
    }
    if let Some(position) = settings.initial_geometry.position {
        player_preferences.set_initial_window_x_anchor_index(match position.horizontal_anchor {
            HorizontalAnchor::Left => 0,
            HorizontalAnchor::Right => 1,
        });
        player_preferences
            .set_initial_window_x_offset_text(position.horizontal_offset.to_string().into());
        player_preferences.set_initial_window_x_unit_index(unit_index(position.horizontal_unit));
        player_preferences.set_initial_window_y_anchor_index(match position.vertical_anchor {
            VerticalAnchor::Bottom => 0,
            VerticalAnchor::Top => 1,
        });
        player_preferences
            .set_initial_window_y_offset_text(position.vertical_offset.to_string().into());
        player_preferences.set_initial_window_y_unit_index(unit_index(position.vertical_unit));
    }
}

pub(crate) fn install_preferences(window: &PreferencesWindow, settings: Settings) {
    window.set_window_resize_option_index(settings.option.index());
    window.set_window_resize_timing_index(settings.timing.index());
    window.set_use_physical_resolution(settings.use_physical_resolution);
    window.set_initial_window_size_enabled(settings.initial_geometry.size.is_some());
    window.set_initial_window_position_enabled(settings.initial_geometry.position.is_some());
    if let Some(size) = settings.initial_geometry.size {
        window.set_initial_window_size_axis_index(match size.axis {
            SizeAxis::Width => 0,
            SizeAxis::Height => 1,
        });
        window.set_initial_window_size_value_text(size.value.to_string().into());
        window.set_initial_window_size_unit_index(unit_index(size.unit));
    }
    if let Some(position) = settings.initial_geometry.position {
        window.set_initial_window_x_anchor_index(match position.horizontal_anchor {
            HorizontalAnchor::Left => 0,
            HorizontalAnchor::Right => 1,
        });
        window.set_initial_window_x_offset_text(position.horizontal_offset.to_string().into());
        window.set_initial_window_x_unit_index(unit_index(position.horizontal_unit));
        window.set_initial_window_y_anchor_index(match position.vertical_anchor {
            VerticalAnchor::Bottom => 0,
            VerticalAnchor::Top => 1,
        });
        window.set_initial_window_y_offset_text(position.vertical_offset.to_string().into());
        window.set_initial_window_y_unit_index(unit_index(position.vertical_unit));
    }
}

fn geometry_from_player(app: &PlayerWindow) -> Result<InitialGeometry, SectionError> {
    let player_preferences = app.player_preferences();
    geometry(GeometryForm {
        size_enabled: player_preferences.get_initial_window_size_enabled(),
        size_axis: player_preferences.get_initial_window_size_axis_index(),
        size_value: player_preferences
            .get_initial_window_size_value_text()
            .as_str(),
        size_unit: player_preferences.get_initial_window_size_unit_index(),
        position_enabled: player_preferences.get_initial_window_position_enabled(),
        x_anchor: player_preferences.get_initial_window_x_anchor_index(),
        x_offset: player_preferences
            .get_initial_window_x_offset_text()
            .as_str(),
        x_unit: player_preferences.get_initial_window_x_unit_index(),
        y_anchor: player_preferences.get_initial_window_y_anchor_index(),
        y_offset: player_preferences
            .get_initial_window_y_offset_text()
            .as_str(),
        y_unit: player_preferences.get_initial_window_y_unit_index(),
    })
}

fn geometry_from_preferences(window: &PreferencesWindow) -> Result<InitialGeometry, SectionError> {
    geometry(GeometryForm {
        size_enabled: window.get_initial_window_size_enabled(),
        size_axis: window.get_initial_window_size_axis_index(),
        size_value: window.get_initial_window_size_value_text().as_str(),
        size_unit: window.get_initial_window_size_unit_index(),
        position_enabled: window.get_initial_window_position_enabled(),
        x_anchor: window.get_initial_window_x_anchor_index(),
        x_offset: window.get_initial_window_x_offset_text().as_str(),
        x_unit: window.get_initial_window_x_unit_index(),
        y_anchor: window.get_initial_window_y_anchor_index(),
        y_offset: window.get_initial_window_y_offset_text().as_str(),
        y_unit: window.get_initial_window_y_unit_index(),
    })
}

/// The initial size and position controls as the window holds them.
struct GeometryForm<'a> {
    size_enabled: bool,
    size_axis: i32,
    size_value: &'a str,
    size_unit: i32,
    position_enabled: bool,
    x_anchor: i32,
    x_offset: &'a str,
    x_unit: i32,
    y_anchor: i32,
    y_offset: &'a str,
    y_unit: i32,
}

fn geometry(form: GeometryForm<'_>) -> Result<InitialGeometry, SectionError> {
    let GeometryForm {
        size_enabled,
        size_axis,
        size_value,
        size_unit,
        position_enabled,
        x_anchor,
        x_offset,
        x_unit,
        y_anchor,
        y_offset,
        y_unit,
    } = form;
    let size = if size_enabled {
        Some(InitialSize {
            axis: match size_axis {
                0 => SizeAxis::Width,
                1 => SizeAxis::Height,
                _ => return Err("Choose width or height for the initial window size".into()),
            },
            value: geometry_value(size_value, size_unit, "initial window size")?,
            unit: geometry_unit(size_unit)?,
        })
    } else {
        None
    };
    let position = if position_enabled {
        Some(InitialPosition {
            horizontal_anchor: match x_anchor {
                0 => HorizontalAnchor::Left,
                1 => HorizontalAnchor::Right,
                _ => return Err("Choose the left or right screen edge".into()),
            },
            horizontal_offset: geometry_value(x_offset, x_unit, "horizontal window offset")?,
            horizontal_unit: geometry_unit(x_unit)?,
            vertical_anchor: match y_anchor {
                0 => VerticalAnchor::Bottom,
                1 => VerticalAnchor::Top,
                _ => return Err("Choose the top or bottom screen edge".into()),
            },
            vertical_offset: geometry_value(y_offset, y_unit, "vertical window offset")?,
            vertical_unit: geometry_unit(y_unit)?,
        })
    } else {
        None
    };
    Ok(InitialGeometry { size, position })
}

fn geometry_value(value: &str, unit_index: i32, label: &'static str) -> Result<u32, SectionError> {
    let value = value
        .trim()
        .parse::<u32>()
        .map_err(|_| SectionError::field(label, FieldReason::NotWhole))?;
    if value == 0 || (geometry_unit(unit_index)? == GeometryUnit::ScreenPercent && value > 100) {
        return Err(SectionError::field(label, FieldReason::OutsideGeometry));
    }
    Ok(value)
}

fn geometry_unit(index: i32) -> Result<GeometryUnit, SectionError> {
    match index {
        0 => Ok(GeometryUnit::Points),
        1 => Ok(GeometryUnit::ScreenPercent),
        _ => Err("Choose points or percent of screen".into()),
    }
}

const fn unit_index(unit: GeometryUnit) -> i32 {
    match unit {
        GeometryUnit::Points => 0,
        GeometryUnit::ScreenPercent => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::{GeometryForm, geometry};

    #[test]
    fn disabled_geometry_does_not_validate_its_inactive_draft_fields() {
        let value = geometry(GeometryForm {
            size_enabled: false,
            size_axis: -1,
            size_value: "not a number",
            size_unit: -1,
            position_enabled: false,
            x_anchor: -1,
            x_offset: "x",
            x_unit: -1,
            y_anchor: -1,
            y_offset: "y",
            y_unit: -1,
        })
        .unwrap();
        assert_eq!(value, riina_core::window_resize::InitialGeometry::default());
    }

    #[test]
    fn enabled_geometry_rejects_non_integer_and_out_of_range_percentages() {
        assert!(
            geometry(GeometryForm {
                size_enabled: true,
                size_axis: 0,
                size_value: "1.5",
                size_unit: 0,
                position_enabled: false,
                x_anchor: 0,
                x_offset: "20",
                x_unit: 0,
                y_anchor: 1,
                y_offset: "20",
                y_unit: 0
            })
            .is_err()
        );
        assert!(
            geometry(GeometryForm {
                size_enabled: true,
                size_axis: 0,
                size_value: "101",
                size_unit: 1,
                position_enabled: false,
                x_anchor: 0,
                x_offset: "20",
                x_unit: 0,
                y_anchor: 1,
                y_offset: "20",
                y_unit: 0
            })
            .is_err()
        );
        assert!(
            geometry(GeometryForm {
                size_enabled: false,
                size_axis: 0,
                size_value: "1280",
                size_unit: 0,
                position_enabled: true,
                x_anchor: 0,
                x_offset: "20",
                x_unit: 0,
                y_anchor: 1,
                y_offset: "101",
                y_unit: 1
            })
            .is_err()
        );
    }
}
