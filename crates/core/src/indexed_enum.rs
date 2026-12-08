//! Positions of unit enums in the menus and segmented controls that show them.

/// Declare the UI order of a unit enum once. Generates `ALL` in that order,
/// `index` and `from_index` for the `i32` positions Slint uses, and a test
/// module that checks every position round-trips. Listing every variant is
/// enforced at compile time.
#[macro_export]
macro_rules! indexed_enum {
    ($name:ident, $tests:ident: $($variant:ident),+ $(,)?) => {
        impl $name {
            /// Every variant in its UI order.
            pub const ALL: [Self; [$(stringify!($variant)),+].len()] = [$(Self::$variant),+];

            /// The variant's position in the UI order.
            #[must_use]
            pub const fn index(self) -> i32 {
                // A variant missing from the order fails to compile here.
                match self {
                    $(Self::$variant)|+ => {}
                }
                let mut position = 0;
                while position < Self::ALL.len() {
                    if Self::ALL[position] as i32 == self as i32 {
                        return position as i32;
                    }
                    position += 1;
                }
                0
            }

            /// The variant at a UI position, if there is one.
            #[must_use]
            pub const fn from_index(index: i32) -> Option<Self> {
                if index < 0 || index as usize >= Self::ALL.len() {
                    None
                } else {
                    Some(Self::ALL[index as usize])
                }
            }
        }

        #[cfg(test)]
        mod $tests {
            use super::$name;

            #[test]
            fn every_position_round_trips() {
                for variant in $name::ALL.iter().copied() {
                    assert_eq!($name::from_index(variant.index()), Some(variant));
                }
                let past = i32::try_from($name::ALL.len()).unwrap();
                assert_eq!($name::from_index(past), None);
                assert_eq!($name::from_index(-1), None);
            }
        }
    };
}
