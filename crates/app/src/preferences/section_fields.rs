//! Preference fields that are copied unchanged between the saved profile and
//! the Slint globals that show or apply them.

/// Read and write one group of preference fields on a Slint global.
pub(crate) trait FieldGlobal<Fields> {
    fn read_fields(&self) -> Fields;
    fn write_fields(&self, fields: &Fields);
}

/// Declare a group of preference fields once. Each field has the same name in
/// `riina_core::Preferences` and the same getter and setter on every listed
/// global. The macro generates the struct, `from_profile`, `put` and a
/// `FieldGlobal` implementation for each global. Fields that need conversion
/// or validation stay hand-written beside the group.
macro_rules! preference_fields {
    (@globals $name:ident $fields:tt) => {};
    (@globals $name:ident $fields:tt $global:ty $(, $rest:ty)*) => {
        impl $crate::preferences::section_fields::FieldGlobal<$name> for $global {
            preference_fields!(@accessors $name $fields);
        }
        preference_fields!(@globals $name $fields $($rest),*);
    };
    (@accessors $name:ident [$($field:ident $get:ident $set:ident)*]) => {
        fn read_fields(&self) -> $name {
            $name {
                $($field: self.$get(),)*
            }
        }

        fn write_fields(&self, fields: &$name) {
            $(self.$set(fields.$field);)*
        }
    };
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            $($field:ident: $type:ty => $get:ident, $set:ident;)*
        }
        globals: $($global:ty),+ $(,)?
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $vis struct $name {
            $(pub(crate) $field: $type,)*
        }

        impl $name {
            pub(crate) fn from_profile(saved: &riina_core::Preferences) -> Self {
                Self {
                    $($field: saved.$field,)*
                }
            }

            pub(crate) fn put(&self, preferences: &mut riina_core::Preferences) {
                $(preferences.$field = self.$field;)*
            }
        }

        preference_fields!(@globals $name [$($field $get $set)*] $($global),+);
    };
}
