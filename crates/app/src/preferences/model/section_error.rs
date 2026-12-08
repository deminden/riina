//! Why the controls of a Settings section could not be read.

use std::fmt;

/// What is wrong with the text or choice in a labelled control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldReason {
    /// "{field} must be a number"
    NotNumber,
    /// "{field} must be a non-negative whole number"
    NotWholeNumber,
    /// "Enter a numeric {field}"
    NotNumeric,
    /// "Enter a finite {field}"
    NotFinite,
    /// "Enter a whole number for {field}"
    NotWhole,
    /// "{field} must be between 1 and 100% or a positive point value"
    OutsideGeometry,
    /// "Invalid {field} selection"
    Selection,
    /// "Invalid {field} action"
    Action,
}

/// A control in a Settings section holds a value that cannot be saved.
#[derive(Debug)]
pub(crate) enum SectionError {
    /// A fixed sentence that names the control and the problem.
    Invalid(&'static str),
    /// A labelled control holds unacceptable text or an unknown choice.
    Field {
        field: &'static str,
        reason: FieldReason,
    },
    /// The settings read from the controls were refused; the text is the refusal.
    Rejected(String),
}

impl SectionError {
    pub(crate) const fn field(field: &'static str, reason: FieldReason) -> Self {
        Self::Field { field, reason }
    }

    /// Report the reason the settings themselves gave for refusing the values.
    pub(crate) fn rejected(error: impl fmt::Display) -> Self {
        Self::Rejected(error.to_string())
    }
}

impl fmt::Display for SectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => formatter.write_str(message),
            Self::Rejected(message) => formatter.write_str(message),
            Self::Field { field, reason } => match reason {
                FieldReason::NotNumber => write!(formatter, "{field} must be a number"),
                FieldReason::NotWholeNumber => {
                    write!(formatter, "{field} must be a non-negative whole number")
                }
                FieldReason::NotNumeric => write!(formatter, "Enter a numeric {field}"),
                FieldReason::NotFinite => write!(formatter, "Enter a finite {field}"),
                FieldReason::NotWhole => write!(formatter, "Enter a whole number for {field}"),
                FieldReason::OutsideGeometry => write!(
                    formatter,
                    "{field} must be between 1 and 100% or a positive point value"
                ),
                FieldReason::Selection => write!(formatter, "Invalid {field} selection"),
                FieldReason::Action => write!(formatter, "Invalid {field} action"),
            },
        }
    }
}

impl std::error::Error for SectionError {}

impl From<&'static str> for SectionError {
    fn from(message: &'static str) -> Self {
        Self::Invalid(message)
    }
}

impl From<SectionError> for String {
    fn from(error: SectionError) -> Self {
        error.to_string()
    }
}
