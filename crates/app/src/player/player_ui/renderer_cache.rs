//! Keep the renderer's compiled shaders and color tables between launches.
use std::path::Path;

/// The engine runs without its configuration folder, which also leaves it with
/// no place for these files. It would then rebuild them before every first
/// frame. A chosen folder and a personal mpv configuration take precedence.
pub(super) fn keep(options: &mut Vec<(String, String)>, preferences: &Path) {
    if options
        .iter()
        .any(|(name, value)| name == "config" && value == "yes")
    {
        return;
    }
    for (option, folder) in [
        ("gpu-shader-cache-dir", "shader_cache"),
        ("icc-cache-dir", "icc_cache"),
    ] {
        if !options.iter().any(|(name, _)| name == option)
            && let Some(path) = preferences.with_file_name(folder).to_str()
        {
            // The engine creates the folder and limits its size.
            options.push((option.into(), path.into()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(options: &[(&str, &str)]) -> Vec<String> {
        let mut options: Vec<_> = options
            .iter()
            .map(|(name, value)| (String::from(*name), String::from(*value)))
            .collect();
        keep(&mut options, Path::new("profile/preferences.json"));
        options.into_iter().map(|(_, value)| value).collect()
    }

    #[test]
    fn renderer_files_stay_beside_the_preferences_unless_chosen_elsewhere() {
        let folder = |name| Path::new("profile").join(name).display().to_string();
        assert_eq!(kept(&[]), [folder("shader_cache"), folder("icc_cache")]);
        assert_eq!(
            kept(&[("gpu-shader-cache-dir", "elsewhere")]),
            ["elsewhere".into(), folder("icc_cache")]
        );
        assert_eq!(kept(&[("config", "yes")]), ["yes"]);
    }
}
