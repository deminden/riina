//! Locale-sensitive numeric entry and display for small player fields.

use icu_decimal::DecimalFormatter;
use icu_decimal::input::{Decimal, FloatPrecision};
use icu_decimal::options::DecimalFormatterOptions;
use icu_locale::Locale;

struct NumberLocale {
    formatter: Option<DecimalFormatter>,
    decimal: char,
    grouping: Option<Grouping>,
    digits: [char; 10],
}

#[derive(Clone, Copy)]
struct Grouping {
    separator: char,
    primary: usize,
    secondary: usize,
}

impl Grouping {
    const ASCII: Self = Self {
        separator: ',',
        primary: 3,
        secondary: 3,
    };

    fn from_integer(integer: &str) -> Option<Self> {
        let separator = integer.chars().find(|character| !character.is_numeric())?;
        let mut groups = integer.rsplit(separator);
        let primary = groups.next()?.chars().count();
        let secondary = groups.next()?.chars().count();
        Some(Self {
            separator,
            primary,
            secondary,
        })
    }

    fn strip(self, integer: &str) -> Option<String> {
        let Some((leading, last)) = integer.rsplit_once(self.separator) else {
            return Some(integer.to_owned());
        };
        if last.len() != self.primary {
            return None;
        }
        let mut groups = leading.split(self.separator);
        let first = groups.next()?;
        if first.is_empty()
            || first.len() > self.secondary
            || groups.any(|group| group.len() != self.secondary)
        {
            return None;
        }
        Some(integer.replace(self.separator, ""))
    }
}

impl NumberLocale {
    fn from_identifier(identifier: Option<&str>) -> Self {
        let formatter = identifier
            .and_then(|identifier| identifier.parse::<Locale>().ok())
            .and_then(|locale| {
                DecimalFormatter::try_new(locale.into(), DecimalFormatterOptions::default()).ok()
            });
        let (decimal, grouping) = formatter
            .as_ref()
            .and_then(|formatter| {
                let value = Decimal::try_from_str("123456789012345.67").ok()?;
                let formatted = formatter.format_to_string(&value);
                let decimal = formatted.chars().rev().find(|digit| !digit.is_numeric())?;
                let (integer, _) = formatted.rsplit_once(decimal)?;
                Some((decimal, Grouping::from_integer(integer)))
            })
            .unwrap_or(('.', Some(Grouping::ASCII)));
        let digits = formatter
            .as_ref()
            .and_then(|formatter| {
                let decimal = Decimal::try_from_str("0123456789").ok()?;
                let digits = formatter
                    .format_to_string(&decimal)
                    .chars()
                    .filter(|character| character.is_numeric())
                    .collect::<Vec<_>>();
                <[char; 10]>::try_from(digits).ok()
            })
            .unwrap_or(ASCII_DIGITS);
        Self {
            formatter,
            decimal,
            grouping,
            digits,
        }
    }

    fn format_localized(&self, value: f64, precision: FloatPrecision) -> Option<String> {
        let formatter = self.formatter.as_ref()?;
        let mut decimal = Decimal::try_from_f64(value, precision).ok()?;
        decimal.trim_end();
        Some(formatter.format_to_string(&decimal))
    }

    fn format(&self, value: f64) -> String {
        self.format_localized(value, FloatPrecision::SignificantDigits(3))
            .unwrap_or_else(|| fallback_format(value, self.decimal))
    }

    fn format_up_to_six_decimals(&self, value: f64) -> String {
        self.format_localized(value, FloatPrecision::Magnitude(-6))
            .unwrap_or_else(|| fallback_format(value, self.decimal))
    }

    fn normalize_entry(&self, value: &str) -> Option<String> {
        normalize_with_symbols(value, self.decimal, self.grouping, &self.digits)
    }
}

const ASCII_DIGITS: [char; 10] = ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'];

thread_local! {
    static NUMBER_LOCALE: std::cell::RefCell<Option<(Option<String>, NumberLocale)>> = const { std::cell::RefCell::new(None) };
}

fn with_locale<T>(action: impl FnOnce(&NumberLocale) -> T) -> T {
    let identifier = crate::platform::language::numeric_locale_identifier();
    NUMBER_LOCALE.with(|locale| with_cached_locale(locale, identifier, action))
}

#[expect(
    clippy::expect_used,
    reason = "The cache is initialized under the same borrow before it is read"
)]
fn with_cached_locale<T>(
    cache: &std::cell::RefCell<Option<(Option<String>, NumberLocale)>>,
    identifier: Option<String>,
    action: impl FnOnce(&NumberLocale) -> T,
) -> T {
    let mut cache = cache.borrow_mut();
    if cache
        .as_ref()
        .is_none_or(|(cached_identifier, _)| cached_identifier != &identifier)
    {
        *cache = Some((
            identifier.clone(),
            NumberLocale::from_identifier(identifier.as_deref()),
        ));
    }
    action(&cache.as_ref().expect("locale cache was initialized").1)
}

pub(crate) fn format_delay(value: f64) -> String {
    with_locale(|locale| locale.format(value))
}

/// A delay formatted for the Quick Settings editor and for menus.
pub(crate) struct DelayReadouts {
    pub(crate) editor: String,
    pub(crate) menu: String,
}

pub(crate) fn format_delay_readouts(value: f64) -> DelayReadouts {
    // Quick Settings uses three significant digits. Menus show decoder precision.
    with_locale(|locale| DelayReadouts {
        editor: locale.format(value),
        menu: locale.format_up_to_six_decimals(value),
    })
}

pub(crate) fn format_up_to_six_decimals(value: f64) -> String {
    with_locale(|locale| locale.format_up_to_six_decimals(value))
}

pub(crate) fn format_cache_amount(bytes: u64, binary: bool) -> String {
    let (base, units) = if binary {
        (1024_u64, ["B", "KiB", "MiB", "GiB"])
    } else {
        (1000_u64, ["B", "KB", "MB", "GB"])
    };
    let unit = (1..=3)
        .rev()
        .find(|&exponent| bytes >= base.pow(exponent))
        .unwrap_or(0);
    let amount = bytes as f64 / base.pow(unit) as f64;
    let number =
        with_locale(|locale| locale.format_localized(amount, FloatPrecision::Magnitude(-2)))
            .unwrap_or_else(|| {
                format!("{amount:.2}")
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_owned()
            });
    format!("{number} {}", units[unit as usize])
}

pub(crate) fn normalize_delay_entry(value: &str) -> Result<String, &'static str> {
    normalize_entry(value).ok_or("Enter a numeric delay in seconds")
}

pub(crate) fn normalize_entry(value: &str) -> Option<String> {
    with_locale(|locale| locale.normalize_entry(value))
}

fn normalize_with_symbols(
    value: &str,
    decimal: char,
    grouping: Option<Grouping>,
    digits: &[char; 10],
) -> Option<String> {
    let localized = value
        .chars()
        .filter(|character| !matches!(*character, '\u{061c}' | '\u{200e}' | '\u{200f}'))
        .map(|character| match character {
            '−' => '-',
            '0'..='9' => character,
            _ => digits
                .iter()
                .position(|digit| *digit == character)
                .map_or(character, |value| char::from(b'0' + value as u8)),
        })
        .collect::<String>();
    let value = localized.trim();
    if value.is_empty() {
        return Some(String::new());
    }
    let (mantissa, exponent) = value.find(['e', 'E']).map_or((value, None), |index| {
        (&value[..index], Some(&value[index..]))
    });
    let mut pieces = mantissa.split(decimal);
    let integer = pieces.next().unwrap_or_default();
    let fraction = pieces.next();
    if pieces.next().is_some() {
        return None;
    }
    let sign = integer.starts_with(['-', '+']);
    let unsigned = if sign { &integer[1..] } else { integer };
    let digits = if let Some(grouping) = grouping {
        grouping.strip(unsigned)?
    } else {
        unsigned.to_owned()
    };
    if digits.chars().any(|character| !character.is_ascii_digit())
        || fraction.is_some_and(|value| value.chars().any(|character| !character.is_ascii_digit()))
    {
        return None;
    }
    let mut normalized = String::with_capacity(value.len());
    if sign {
        normalized.push(integer.chars().next().unwrap_or_default());
    }
    normalized.push_str(&digits);
    if let Some(fraction) = fraction {
        normalized.push('.');
        normalized.push_str(fraction);
    }
    if let Some(exponent) = exponent {
        if exponent.len() < 2
            || !exponent[1..]
                .trim_start_matches(['+', '-'])
                .chars()
                .all(|character| character.is_ascii_digit())
        {
            return None;
        }
        normalized.push_str(exponent);
    }
    Some(normalized)
}

fn fallback_format(value: f64, decimal: char) -> String {
    let mut formatted = format!("{value:.6}");
    while formatted.ends_with('0') {
        formatted.pop();
    }
    if formatted.ends_with('.') {
        formatted.pop();
    }
    if decimal != '.' {
        formatted = formatted.replace('.', &decimal.to_string());
    }
    formatted
}

#[cfg(test)]
mod tests {
    use super::{NumberLocale, fallback_format, with_cached_locale};
    use riina_core::{Command, speed_controls};
    use std::cell::RefCell;

    #[test]
    fn icu_delay_formatting_matches_locale_decimal_and_grouping() {
        let german = NumberLocale::from_identifier(Some("de-DE"));
        assert_eq!(german.format(1_234.5), "1.230");
        assert_eq!(german.normalize_entry("1.234,5"), Some("1234.5".into()));
        assert_eq!(german.format(12.3456), "12,3");
        assert_eq!(german.format_up_to_six_decimals(12.3456789), "12,345679");
        assert_eq!(german.format(1.0), "1");
    }

    #[test]
    fn localized_entry_parses_decimal_and_grouping_symbols() {
        let german = NumberLocale::from_identifier(Some("de-DE"));
        assert_eq!(
            german.normalize_entry("-12,345678"),
            Some("-12.345678".into())
        );
        let english = NumberLocale::from_identifier(Some("en-US"));
        assert_eq!(
            english.normalize_entry("1,234,567.89"),
            Some("1234567.89".into())
        );
    }

    #[test]
    fn localized_entry_rejects_malformed_grouping_and_extra_decimal_marks() {
        let german = NumberLocale::from_identifier(Some("de-DE"));
        for value in ["12.34,5", "1,2,3", "1.2.3", "1,2.3"] {
            assert_eq!(german.normalize_entry(value), None, "{value}");
        }
    }

    #[test]
    fn playback_speed_round_trips_six_decimals_with_locale_specific_grouping_and_digits() {
        for (identifier, value, displayed) in [
            ("de-DE", 1_234.567_891, "1.234,567891"),
            ("en-IN", 123_456.25, "1,23,456.25"),
            ("ar-EG-u-nu-arab", 1.25, "١٫٢٥"),
        ] {
            let locale = NumberLocale::from_identifier(Some(identifier));
            assert_eq!(
                locale.format_up_to_six_decimals(value),
                displayed,
                "{identifier}"
            );
            let normalized = locale.normalize_entry(displayed).unwrap();
            assert_eq!(
                speed_controls::from_text(&normalized),
                Ok(Command::Speed(value))
            );
        }
        let german = NumberLocale::from_identifier(Some("de-DE"));
        let normalized = german.normalize_entry("1,2345675").unwrap();
        assert_eq!(
            speed_controls::from_text(&normalized),
            Ok(Command::Speed(1.234567))
        );
    }

    #[test]
    fn fallback_delay_format_uses_locale_decimal_and_omits_zeroes() {
        assert_eq!(fallback_format(1.25, ','), "1,25");
        assert_eq!(fallback_format(1.0, ','), "1");
    }

    #[test]
    fn native_digits_and_directional_marks_round_trip_with_icu_locale_data() {
        let arabic = NumberLocale::from_identifier(Some("ar-EG"));
        let displayed = arabic.format(1_234.5);
        assert_eq!(arabic.normalize_entry(&displayed), Some("1230".into()));
        let displayed_negative = arabic.format(-12.345);
        assert_eq!(
            arabic.normalize_entry(&displayed_negative),
            Some("-12.3".into())
        );
    }

    #[test]
    fn cached_formatter_refreshes_when_the_system_locale_changes() {
        let cache = RefCell::new(None);
        let german = with_cached_locale(&cache, Some("de-DE".into()), |locale| locale.format(1.25));
        let english =
            with_cached_locale(&cache, Some("en-US".into()), |locale| locale.format(1.25));
        assert_eq!(german, "1,25");
        assert_eq!(english, "1.25");
    }
}
