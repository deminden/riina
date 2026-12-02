//! Specialize the menu steps whose arguments can follow the active profile.
use riina_core::key_bindings::{ActionKind, Mapping, parse_mpv_input};

#[derive(Clone, Copy)]
pub(super) enum Step {
    Seek(f64),
    Speed(f64),
    Volume(f64),
}

impl Step {
    pub(super) fn from_mapping(mapping: &Mapping) -> Option<Self> {
        if mapping.kind != ActionKind::Mpv {
            return None;
        }
        let commands = parse_mpv_input(&mapping.action).ok()?;
        let [command] = commands.as_slice() else {
            return None;
        };
        if !command.prefixes().is_empty() {
            return None;
        }
        let args = command.arguments();
        let number = |value: &str| value.parse::<f64>().ok().filter(|value| value.is_finite());
        match args.first()?.as_str() {
            "seek" => {
                let [_, value, flags @ ..] = args else {
                    return None;
                };
                let mut relative = false;
                let mut exact = false;
                for flag in flags.iter().flat_map(|flags| flags.split('+')) {
                    match flag {
                        "relative" if !relative => relative = true,
                        "exact" if !exact => exact = true,
                        _ => return None,
                    }
                }
                Some(Self::Seek(number(value)?))
            }
            "multiply" if args.len() == 3 && args[1] == "speed" => {
                Some(Self::Speed(number(&args[2])?))
            }
            "add" if args.len() == 3 && args[1] == "volume" => {
                Some(Self::Volume(number(&args[2])?))
            }
            _ => None,
        }
    }

    pub(super) fn amount(self, menu_index: usize) -> Option<f64> {
        let (value, range) = match (self, menu_index) {
            (Self::Seek(value), 2) => (value, 5.0..=60.0),
            (Self::Seek(value), 3) => (value, -60.0..=-5.0),
            (Self::Speed(value), 7) => (value, 1.5..=3.0),
            (Self::Speed(value), 8) => (value, f64::MIN_POSITIVE..=0.7),
            (Self::Speed(value), 9) => (value, 1.01..=1.49),
            (Self::Speed(value), 10) => (value, 0.71..=0.99),
            (Self::Volume(value), 33) => (value, 5.0..=10.0),
            (Self::Volume(value), 34) => (value, -10.0..=-5.0),
            (Self::Volume(value), 35) => (value, 1.0..=2.0),
            (Self::Volume(value), 36) => (value, -2.0..=-1.0),
            _ => return None,
        };
        range.contains(&value).then_some(value.abs())
    }
}
