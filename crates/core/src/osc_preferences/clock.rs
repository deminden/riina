use super::ArrowAction;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(i32)]
pub enum TimePrecision {
    #[default]
    Seconds,
    Tenths,
    Hundredths,
    Milliseconds,
}

impl TimePrecision {
    #[must_use]
    pub fn from_index(index: i32) -> Option<Self> {
        let index = usize::try_from(index).ok()?;
        [
            Self::Seconds,
            Self::Tenths,
            Self::Hundredths,
            Self::Milliseconds,
        ]
        .get(index)
        .copied()
    }

    #[must_use]
    pub const fn index(self) -> i32 {
        self as i32
    }

    #[must_use]
    pub fn elapsed_label(self, elapsed: Option<f64>) -> String {
        clock_label(elapsed, self, false)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct ControllerOptions {
    #[serde(skip_serializing_if = "ArrowAction::is_default")]
    pub arrow_action: ArrowAction,
    pub stick_to_center: bool,
    pub show_remaining_time: bool,
    pub scale_remaining_time: bool,
    pub time_precision: TimePrecision,
}

impl Default for ControllerOptions {
    fn default() -> Self {
        Self {
            arrow_action: ArrowAction::default(),
            stick_to_center: true,
            show_remaining_time: false,
            scale_remaining_time: false,
            time_precision: TimePrecision::Seconds,
        }
    }
}

impl ControllerOptions {
    #[must_use]
    pub fn elapsed_label(self, elapsed: Option<f64>) -> String {
        self.time_precision.elapsed_label(elapsed)
    }

    #[must_use]
    pub fn end_label(self, playback: &crate::Playback) -> String {
        let duration = playback.timeline_duration();
        let seconds = match (
            duration,
            self.show_remaining_time,
            self.scale_remaining_time,
        ) {
            (None, _, _) => None,
            (total, false, _) => total,
            (Some(_), true, false) => playback.remaining_time,
            (Some(_), true, true) => playback.scaled_remaining_time,
        };
        clock_label(seconds, self.time_precision, self.show_remaining_time)
    }
}

fn clock_label(seconds: Option<f64>, precision: TimePrecision, remaining: bool) -> String {
    let Some(seconds) = seconds.filter(|value| value.is_finite() && *value >= 0.0) else {
        return "--:--".into();
    };
    let seconds = seconds.abs().min(359_999_999.0);
    let floor = seconds.floor();
    let mut whole = floor as u64;
    let digits = precision as usize;
    let second_field = if digits == 0 {
        // Whole seconds use Now Playing's half-down rounding.
        whole += u64::from(seconds - floor > 0.5);
        format!("{:02}", whole % 60)
    } else {
        // IINA rounds the seconds field within the minute. Scaling the
        // complete timestamp can create a tie that the source value never had.
        let within_minute = seconds % 60.0;
        let width = digits + 3;
        let mut field = format!("{within_minute:0width$.digits$}");
        if field.starts_with("60") {
            whole += 60;
            field.replace_range(..2, "00");
        }
        field
    };
    let (hours, minutes) = (whole / 3600, whole / 60 % 60);
    let sign = if remaining { "-" } else { "" };
    if hours > 0 {
        format!("{sign}{hours}:{minutes:02}:{second_field}")
    } else {
        format!("{sign}{minutes:02}:{second_field}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_clock_rounds_and_uses_the_selected_native_remaining_value() {
        let mut options = ControllerOptions::default();
        let mut playback = crate::Playback {
            duration: Some(123.5),
            remaining_time: Some(51.5),
            scaled_remaining_time: Some(25.75),
            ..Default::default()
        };
        assert_eq!(options.end_label(&playback), "02:03");
        assert_eq!(options.elapsed_label(Some(59.51)), "01:00");
        options.show_remaining_time = true;
        options.time_precision = TimePrecision::Hundredths;
        assert_eq!(options.end_label(&playback), "-00:51.50");
        options.scale_remaining_time = true;
        assert_eq!(options.end_label(&playback), "-00:25.75");
        assert_eq!(options.elapsed_label(Some(3599.999)), "1:00:00.00");
        assert_eq!(options.elapsed_label(Some(11.1)), "00:11.10");
        playback.begin_load();
        assert_eq!(options.end_label(&playback), "--:--");
        assert_eq!(options.elapsed_label(Some(f64::NAN)), "--:--");
    }

    #[test]
    fn fractional_clock_rounds_the_seconds_field_before_carrying() {
        for (precision, time, expected) in [
            (TimePrecision::Tenths, 61.15, "01:01.1"),
            (TimePrecision::Hundredths, 59.995, "00:59.99"),
            (TimePrecision::Hundredths, 119.995, "02:00.00"),
            (TimePrecision::Hundredths, 60.005, "01:00.01"),
            (TimePrecision::Milliseconds, 3600.0005, "1:00:00.001"),
            (TimePrecision::Milliseconds, -0.0, "00:00.000"),
        ] {
            assert_eq!(precision.elapsed_label(Some(time)), expected);
        }
    }
}
