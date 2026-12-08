//! Hand URLs, folders and files to the system shell.
#[cfg_attr(target_os = "windows", path = "shell_open/windows.rs")]
#[cfg_attr(target_os = "macos", path = "shell_open/macos.rs")]
#[cfg_attr(target_os = "linux", path = "shell_open/linux.rs")]
mod native;
use native::open_shell_url;
pub(crate) use native::{open_associated_path, system_trash_name};

pub fn is_http_url(value: &str) -> bool {
    validate_browser_url(value).is_ok()
}

pub fn open_http_url_in_browser(value: &str) -> std::io::Result<()> {
    let url = validate_browser_url(value)?;
    open_shell_url(&url)
}

pub(crate) fn plugin_email_link(address: &str) -> Option<url::Url> {
    let (user, domain) = address.split_once('@')?;
    if user.is_empty()
        || domain.is_empty()
        || address.chars().any(|c| c.is_whitespace() || c.is_control())
        || domain.contains(['@', '/', '\\', '?', '#', ':', '%'])
        || user.contains([',', ';', '<', '>'])
    {
        return None;
    }
    let domain = url::Url::parse(&format!("https://{domain}")).ok()?;
    let host = domain.domain()?;
    let user = url::form_urlencoded::byte_serialize(user.as_bytes()).collect::<String>();
    url::Url::parse(&format!("mailto:{user}@{host}")).ok()
}

pub(crate) fn open_plugin_contact_email(value: &str) -> std::io::Result<()> {
    let url = plugin_email_link(value).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Invalid author email address",
        )
    })?;
    open_shell_url(&url)
}

fn validate_browser_url(value: &str) -> std::io::Result<url::Url> {
    let Some((scheme, remainder)) = value.split_once(':') else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Only absolute HTTP and HTTPS URLs can open in a browser",
        ));
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Only HTTP and HTTPS playlist entries can open in a browser",
        ));
    }
    let has_authority = remainder
        .strip_prefix("//")
        .and_then(|value| value.split(['/', '?', '#']).next())
        .is_some_and(|host| !host.is_empty());
    if !has_authority || value.trim() != value {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Only absolute HTTP and HTTPS URLs can open in a browser",
        ));
    }
    let url = url::Url::parse(value)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidInput, error))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Only HTTP and HTTPS playlist entries can open in a browser",
        ));
    }
    Ok(url)
}

pub fn screenshot_directory(configured: Option<&str>) -> std::io::Result<std::path::PathBuf> {
    let directory = if let Some(path) = configured {
        if path == "~" || path.starts_with("~/") || path.starts_with("~\\") {
            let home = dirs::home_dir()
                .ok_or_else(|| std::io::Error::other("The home directory is unavailable"))?;
            if path == "~" {
                home
            } else {
                home.join(&path[2..])
            }
        } else {
            std::path::PathBuf::from(path)
        }
    } else {
        dirs::picture_dir()
            .ok_or_else(|| std::io::Error::other("The Pictures directory is unavailable"))?
            .join("Screenshots")
    };
    std::fs::create_dir_all(&directory)?;
    Ok(directory)
}

pub(crate) fn open_screenshot_directory(configured: Option<&str>) -> std::io::Result<()> {
    open_directory(&screenshot_directory(configured)?)
}

pub fn open_directory(path: &std::path::Path) -> std::io::Result<()> {
    open_associated_path(path)
}

pub fn reveal_file(path: &std::path::Path) -> std::io::Result<()> {
    reveal_files(&[path.to_path_buf()])
}

pub(crate) fn reveal_files(paths: &[std::path::PathBuf]) -> std::io::Result<()> {
    super::file_reveal::reveal_files(paths)
}

#[cfg(test)]
mod browser_url_tests {
    use super::{is_http_url, validate_browser_url};

    #[test]
    fn browser_action_accepts_only_absolute_http_urls() {
        for value in [
            "https://example.com/watch?v=1",
            "http://localhost:8080/video",
            "HTTPS://EXAMPLE.COM/VIDEO",
        ] {
            assert!(is_http_url(value));
            assert!(validate_browser_url(value).is_ok());
        }
        for value in [
            "file:///C:/movie.mkv",
            "ftp://example.com/movie.mkv",
            "javascript:alert(1)",
            "https:///missing-host",
            "relative/path",
        ] {
            assert!(!is_http_url(value));
            assert!(validate_browser_url(value).is_err());
        }
    }
}
