//! Playback speed edits retain double precision across the UI boundary.
use crate::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeedInputError {
    NonFinitePosition,
    InvalidNumber,
    BelowMinimum,
    UnsupportedRange,
}

impl std::fmt::Display for SpeedInputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NonFinitePosition => "Enter a finite speed position",
            Self::InvalidNumber => "Enter a numeric playback speed",
            Self::BelowMinimum => "Enter a playback speed of at least 0.01",
            Self::UnsupportedRange => "Playback speed is outside the supported range",
        })
    }
}

impl std::error::Error for SpeedInputError {}

pub fn slider_position(speed: f64) -> f64 {
    (speed / 0.25).ln() / 64.0_f64.ln() * 24.0
}

pub fn from_slider(position: f64) -> Result<Command, SpeedInputError> {
    if !position.is_finite() {
        return Err(SpeedInputError::NonFinitePosition);
    }
    let tick = position.clamp(0.0, 24.0).round();
    // Four ticks double the rate. Integral binary exponents keep exact
    // octaves from rounding up by an extra hundredth.
    let speed = 2.0_f64.powf(tick / 4.0 - 2.0);
    Ok(Command::Speed((speed * 100.0).ceil() / 100.0))
}

pub fn from_text(text: &str) -> Result<Command, SpeedInputError> {
    parse_speed(text).map(Command::Speed)
}

pub fn parse_speed(text: &str) -> Result<f64, SpeedInputError> {
    let text = text.trim();
    let speed = if text.is_empty() {
        1.0
    } else {
        text.parse::<f64>()
            .map_err(|_| SpeedInputError::InvalidNumber)?
    };
    normalize_speed(speed)
}

pub fn normalize_speed(speed: f64) -> Result<f64, SpeedInputError> {
    if !speed.is_finite() || speed < 0.01 {
        return Err(SpeedInputError::BelowMinimum);
    }
    // Positive half-down rounding limits custom precision before dispatch;
    // libmpv can echo an unrounded request despite using six decimal places.
    let scaled = speed * 1_000_000.0;
    let speed = if scaled.is_finite() {
        (scaled - 0.5).ceil() / 1_000_000.0
    } else {
        // At this magnitude an f64 has no fractional decimal precision left.
        // Do not manufacture infinity merely while formatting a finite request.
        speed
    };
    let command = Command::Speed(speed);
    command
        .mpv_args()
        .map_err(|_| SpeedInputError::UnsupportedRange)?;
    Ok(speed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_ticks_cover_reference_octaves_and_round_intermediate_rates() {
        for (tick, speed) in [
            (0.0, 0.25),
            (3.0, 0.43),
            (4.0, 0.5),
            (7.0, 0.85),
            (8.0, 1.0),
            (9.0, 1.19),
            (11.0, 1.69),
            (12.0, 2.0),
            (16.0, 4.0),
            (20.0, 8.0),
            (24.0, 16.0),
        ] {
            assert_eq!(from_slider(tick), Ok(Command::Speed(speed)));
        }
        assert_eq!(slider_position(1.0), 8.0);
        assert_eq!(slider_position(4.0), 16.0);
        assert_eq!(from_slider(8.6), Ok(Command::Speed(1.19)));
        assert!(from_slider(f64::NAN).is_err());
    }

    #[test]
    fn numeric_speed_keeps_six_decimals_and_does_not_snap_to_ticks() {
        for (input, speed) in [
            ("", 1.0),
            ("0.01", 0.01),
            ("1.2345674", 1.234567),
            ("1.2345675", 1.234567),
            ("1.2345676", 1.234568),
            ("32", 32.0),
            ("101", 101.0),
        ] {
            assert_eq!(from_text(input), Ok(Command::Speed(speed)));
        }
        for invalid in ["NaN", "inf", "-1", "0", "0.009", "bad"] {
            assert!(from_text(invalid).is_err());
        }
        assert_eq!(from_text("1e308"), Ok(Command::Speed(1e308)));
    }
}
