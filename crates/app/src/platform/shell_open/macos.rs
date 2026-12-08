//! Hand URLs and paths to LaunchServices through `open`.

pub(crate) fn system_trash_name() -> &'static str {
    "Trash"
}

pub(super) fn open_shell_url(url: &url::Url) -> std::io::Result<()> {
    std::process::Command::new("open")
        .arg(url.as_str())
        .spawn()?;
    Ok(())
}

pub(crate) fn open_associated_path(path: &std::path::Path) -> std::io::Result<()> {
    std::process::Command::new("open").arg(path).spawn()?;
    Ok(())
}
