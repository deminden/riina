//! Conversions between Rust collections and Slint models.
use slint_runtime::{Model, ModelRc, SharedString, VecModel};

/// Copy a string model into owned strings.
pub fn strings(model: &ModelRc<SharedString>) -> Vec<String> {
    model.iter().map(String::from).collect()
}

/// A model of the given string-like values.
pub fn string_model<I>(values: I) -> ModelRc<SharedString>
where
    I: IntoIterator,
    I::Item: Into<SharedString>,
{
    row_model(values.into_iter().map(Into::into).collect::<Vec<_>>())
}

/// Copy a model's rows.
pub fn rows<T: Clone + 'static>(model: &ModelRc<T>) -> Vec<T> {
    model.iter().collect()
}

/// A model that owns the given rows.
pub fn row_model<T: Clone + 'static>(values: impl Into<VecModel<T>>) -> ModelRc<T> {
    ModelRc::new(values.into())
}

#[cfg(test)]
mod tests {
    use super::{row_model, rows, string_model, strings};
    use slint_runtime::Model;

    #[test]
    fn rows_and_strings_round_trip_through_models() {
        let model = row_model(vec![3, 1, 2]);
        assert_eq!(model.row_count(), 3);
        assert_eq!(rows(&model), [3, 1, 2]);
        let labels = string_model(["one", "two"]);
        assert_eq!(strings(&labels), ["one", "two"]);
        assert_eq!(
            strings(&string_model(Vec::<String>::new())),
            Vec::<String>::new()
        );
    }
}
