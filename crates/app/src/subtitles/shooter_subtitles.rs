//! Bounded Shooter.cn lookup for subtitles matching local video content.

use crate::http::{RequestPolicy, agent_config, format_api_error};
use crate::subtitles::SubtitleProviderError;
use md5::{Digest, Md5};
use serde::Deserialize;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    time::Duration,
};
use ureq::Agent;
use url::Url;

const API_URL: &str = "https://www.shooter.cn/api/subapi.php";
const MIN_MEDIA_BYTES: u64 = 12 * 1024;
const SAMPLE_BYTES: usize = 4096;
const MAX_RESULTS: usize = 100;
const MAX_API_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SUBTITLE_BYTES: u64 = 16 * 1024 * 1024;
const ERROR_OVERRIDES: &[(u16, &str)] = &[(
    429,
    "Shooter.cn rate limited this request. Try again later.",
)];

#[derive(Debug)]
pub(crate) struct Match {
    position: usize,
    extension: String,
    url: Url,
}

#[derive(Deserialize)]
struct ApiEntry {
    #[serde(default, rename = "Files")]
    files: Vec<ApiFile>,
}

#[derive(Deserialize)]
struct ApiFile {
    #[serde(default, rename = "Ext")]
    extension: String,
    #[serde(default, rename = "Link")]
    link: String,
}

pub(crate) fn search(media_path: &Path) -> Result<Vec<Match>, SubtitleProviderError> {
    let path = media_path
        .to_str()
        .ok_or("Shooter.cn search requires a local path representable as UTF-8.")?;
    let (hash, _) = shooter_hash(media_path)?;
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("filehash", &hash)
        .append_pair("pathinfo", path)
        .append_pair("format", "json")
        .finish();
    let mut response = agent()
        .post(API_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .send(body.as_bytes())
        .map_err(|error| {
            SubtitleProviderError::Api(format_api_error(
                "Shooter.cn",
                "search",
                error,
                ERROR_OVERRIDES,
            ))
        })?;
    if response.status().is_redirection() {
        return Err(
            "Shooter.cn redirected the subtitle search; the redirect was not followed.".into(),
        );
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_API_BYTES)
        .read_to_vec()
        .map_err(SubtitleProviderError::failed(
            "Could not read Shooter.cn search results",
        ))?;
    decode_matches(&bytes)
}

fn decode_matches(bytes: &[u8]) -> Result<Vec<Match>, SubtitleProviderError> {
    if bytes == [0xff] || bytes.is_empty() {
        return Ok(Vec::new());
    }
    let entries: Vec<ApiEntry> = serde_json::from_slice(bytes).map_err(
        SubtitleProviderError::failed("Shooter.cn returned invalid search data"),
    )?;
    let mut rows = Vec::new();
    for (index, entry) in entries.into_iter().take(MAX_RESULTS).enumerate() {
        let Some((extension, url)) = entry.files.into_iter().find_map(|file| {
            let extension = file.extension.trim_start_matches('.').to_ascii_lowercase();
            if !is_supported_subtitle(&extension) {
                return None;
            }
            Some((extension, checked_download_url(&file.link).ok()?))
        }) else {
            continue;
        };
        rows.push(Match {
            position: index + 1,
            extension,
            url,
        });
    }
    Ok(rows)
}

impl Match {
    pub(crate) fn file_name(&self) -> String {
        format!("shooter-{}.{}", self.position, self.extension)
    }

    pub(crate) fn download(&self) -> Result<Vec<u8>, SubtitleProviderError> {
        let mut response = agent().get(self.url.as_str()).call().map_err(|error| {
            SubtitleProviderError::Api(format_api_error(
                "Shooter.cn",
                "download",
                error,
                ERROR_OVERRIDES,
            ))
        })?;
        if response.status().is_redirection() {
            return Err(
                "Shooter.cn redirected the subtitle download; the redirect was not followed."
                    .into(),
            );
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_SUBTITLE_BYTES)
            .read_to_vec()
            .map_err(SubtitleProviderError::failed(
                "Could not read the Shooter.cn subtitle",
            ))?;
        if bytes.is_empty() {
            return Err("Shooter.cn returned an empty subtitle file.".into());
        }
        Ok(bytes)
    }
}

#[expect(
    clippy::expect_used,
    reason = "Formatting into a String cannot return an I/O error"
)]
fn shooter_hash(path: &Path) -> Result<(String, u64), SubtitleProviderError> {
    let mut file = File::open(path).map_err(SubtitleProviderError::failed(
        "Could not open local media for Shooter.cn matching",
    ))?;
    let size = file
        .metadata()
        .map_err(SubtitleProviderError::failed(
            "Could not inspect local media for Shooter.cn matching",
        ))?
        .len();
    if size < MIN_MEDIA_BYTES {
        return Err("Shooter.cn requires a local media file of at least 12 KiB.".into());
    }
    let offsets = [4096, size / 3 * 2, size / 3, size - 8192];
    let mut hash = String::with_capacity(4 * 32 + 3);
    let mut sample = [0_u8; SAMPLE_BYTES];
    for (index, offset) in offsets.into_iter().enumerate() {
        file.seek(SeekFrom::Start(offset))
            .and_then(|_| file.read_exact(&mut sample))
            .map_err(SubtitleProviderError::failed(
                "Could not read local media for Shooter.cn matching",
            ))?;
        if index != 0 {
            hash.push(';');
        }
        for byte in Md5::digest(sample).iter() {
            use std::fmt::Write as _;
            write!(hash, "{byte:02x}").expect("writing into a String cannot fail");
        }
    }
    Ok((hash, size))
}

fn agent() -> Agent {
    agent_config(
        Duration::from_secs(20),
        RequestPolicy::HttpsWithoutRedirects,
    )
    .new_agent()
}

fn checked_download_url(raw: &str) -> Result<Url, SubtitleProviderError> {
    let url = Url::parse(raw).map_err(SubtitleProviderError::failed(
        "Shooter.cn returned an invalid subtitle URL",
    ))?;
    let host = url.host_str().unwrap_or_default();
    if url.scheme() != "https"
        || !(host == "shooter.cn" || host.ends_with(".shooter.cn"))
        || url.username() != ""
        || url.password().is_some()
    {
        return Err("Shooter.cn returned a download URL outside its secure service.".into());
    }
    Ok(url)
}

fn is_supported_subtitle(extension: &str) -> bool {
    matches!(
        extension,
        "srt" | "ass" | "ssa" | "vtt" | "sup" | "sub" | "idx"
    )
}

#[cfg(test)]
mod tests {
    use super::{checked_download_url, decode_matches, shooter_hash};
    use riina_test_support::TempDir;

    #[test]
    fn parses_shooter_response_and_filters_unsupported_or_external_files() {
        let json = br#"[
            {"Desc":"Release A","Files":[
                {"Ext":"zip","Link":"https://www.shooter.cn/a.zip"},
                {"Ext":".SRT","Link":"https://dl.shooter.cn/a.srt"},
                {"Ext":"ass","Link":"https://elsewhere.example/a.ass"}
            ]},
            {"Desc":"unsafe","Files":[{"Ext":"srt","Link":"http://shooter.cn/a.srt"}]},
            {"Files":[{"Ext":"ASS","Link":"https://dl.shooter.cn/b"}]}
        ]"#;
        let rows = decode_matches(json).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].file_name(), "shooter-1.srt");
        assert_eq!(rows[0].url.as_str(), "https://dl.shooter.cn/a.srt");
        assert_eq!(rows[1].file_name(), "shooter-3.ass");
        assert_eq!(rows[1].url.as_str(), "https://dl.shooter.cn/b");
        assert!(decode_matches(&[0xff]).unwrap().is_empty());
    }

    #[test]
    fn hashes_only_four_bounded_samples_from_local_media() {
        let directory = TempDir::new("riina-shooter-hash").unwrap();
        let path = directory.path().join("sample.bin");
        let bytes = (0..16 * 1024)
            .map(|value| (value % 251) as u8)
            .collect::<Vec<_>>();
        std::fs::write(&path, bytes).unwrap();
        let (hash, size) = shooter_hash(&path).unwrap();
        assert_eq!(size, 16 * 1024);
        assert_eq!(hash.split(';').count(), 4);
        assert!(hash.split(';').all(|part| part.len() == 32));
    }

    #[test]
    fn rejects_too_small_media_and_unsafe_download_urls() {
        let directory = TempDir::new("riina-shooter-small").unwrap();
        let path = directory.path().join("sample.bin");
        std::fs::write(&path, [0_u8; 4096]).unwrap();
        assert!(
            shooter_hash(&path)
                .unwrap_err()
                .to_string()
                .contains("12 KiB")
        );
        assert!(checked_download_url("http://www.shooter.cn/a.srt").is_err());
        assert!(checked_download_url("https://shooter.cn@attacker.example/a.srt").is_err());
        assert!(checked_download_url("https://attacker.example/a.srt").is_err());
    }

    #[test]
    fn shooter_errors_keep_their_text() {
        assert_eq!(
            checked_download_url("https://example.com/a.srt")
                .unwrap_err()
                .to_string(),
            "Shooter.cn returned a download URL outside its secure service."
        );
        assert_eq!(
            checked_download_url("not a url").unwrap_err().to_string(),
            "Shooter.cn returned an invalid subtitle URL: relative URL without a base"
        );
        assert!(
            decode_matches(b"{")
                .unwrap_err()
                .to_string()
                .starts_with("Shooter.cn returned invalid search data: ")
        );
    }
}
