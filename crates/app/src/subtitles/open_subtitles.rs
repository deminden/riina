//! Bounded client for the OpenSubtitles REST endpoints used by the player.

use crate::http::{self, format_api_error};
use crate::online_subtitles_preferences::{provider as provider_from_index, provider_index};
use crate::subtitles::SubtitleProviderError;
use riina_core::online_subtitles::Provider;
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::BTreeSet,
    io::{Read, Seek, SeekFrom},
    path::Path,
    time::Duration,
};
use ureq::Agent;
use url::Url;

mod cache;
mod window;
pub(crate) use cache::{PendingSubtitle, download_cache_root};
use cache::{safe_file_name, save_download, save_vobsub};
pub(crate) use window::{SearchWindowGuard, connect_player};

const API_ROOT: &str = "https://api.opensubtitles.com/api/v1/";
const MAX_JSON_BYTES: u64 = 8 * 1024 * 1024;
pub(crate) const MAX_SUBTITLE_BYTES: u64 = 16 * 1024 * 1024;
const HASH_CHUNK_BYTES: usize = 64 * 1024;
// The provider documents the "Application vVersion" form for its API.
const API_USER_AGENT: &str = concat!("Riina v", env!("CARGO_PKG_VERSION"));
const ERROR_OVERRIDES: &[(u16, &str)] = &[
    (401, "OpenSubtitles rejected the API key or this request."),
    (403, "OpenSubtitles rejected the API key or this request."),
    (
        406,
        "OpenSubtitles download quota is unavailable for this account.",
    ),
    (429, "OpenSubtitles rate limit reached. Try again later."),
];

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResultRow {
    provider: ChoiceProvider,
    pub(crate) file_id: u64,
    pub(crate) file_name: String,
    pub(crate) language: String,
    pub(crate) release: String,
    pub(crate) year: Option<u16>,
    pub(crate) downloads: Option<u64>,
    pub(crate) rating: Option<f32>,
    pub(crate) uploaded_at: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChoiceProvider {
    OpenSubtitles,
    Assrt,
}

impl ChoiceProvider {
    fn for_provider(provider: Provider) -> Option<Self> {
        match provider {
            Provider::OpenSubtitles => Some(Self::OpenSubtitles),
            Provider::Assrt => Some(Self::Assrt),
            Provider::Shooter => None,
        }
    }

    fn provider(self) -> Provider {
        match self {
            Self::OpenSubtitles => Provider::OpenSubtitles,
            Self::Assrt => Provider::Assrt,
        }
    }
}

/// The service sends null for some values that it does not know.
fn or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Option::deserialize(deserializer).map(Option::unwrap_or_default)
}

#[derive(Serialize)]
struct DownloadRequest {
    file_id: u64,
}

#[derive(Deserialize)]
struct SearchResponse {
    #[serde(default, deserialize_with = "or_default")]
    data: Vec<SearchEntry>,
}

#[derive(Deserialize)]
struct SearchEntry {
    #[serde(default, deserialize_with = "or_default")]
    attributes: SearchAttributes,
}

#[derive(Default, Deserialize)]
struct SearchAttributes {
    #[serde(default, deserialize_with = "or_default")]
    download_count: u64,
    #[serde(default, deserialize_with = "or_default")]
    feature_details: FeatureDetails,
    #[serde(default, deserialize_with = "or_default")]
    files: Vec<SubtitleFile>,
    #[serde(default, deserialize_with = "or_default")]
    language: String,
    #[serde(default)]
    ratings: Option<f32>,
    #[serde(default)]
    release: Option<String>,
}

#[derive(Default, Deserialize)]
struct FeatureDetails {
    #[serde(default, deserialize_with = "or_default")]
    title: String,
    #[serde(default)]
    year: Option<u16>,
}

#[derive(Deserialize)]
struct SubtitleFile {
    file_id: u64,
    #[serde(default, deserialize_with = "or_default")]
    file_name: String,
}

#[derive(Deserialize)]
struct DownloadResponse {
    link: String,
    #[serde(default, deserialize_with = "or_default")]
    file_name: String,
}

fn search(
    api_key: &str,
    media_path: Option<&Path>,
    title: &str,
    languages: &str,
) -> Result<Vec<ResultRow>, SubtitleProviderError> {
    let key = checked_api_key(api_key)?;
    let url = search_url(media_path, title, languages)?;
    let bytes = request(&agent(), &url, &key)?.body;
    let response: SearchResponse = serde_json::from_slice(&bytes).map_err(
        SubtitleProviderError::failed("OpenSubtitles returned invalid search data"),
    )?;
    Ok(response
        .data
        .into_iter()
        .filter_map(|entry| {
            let file = entry.attributes.files.into_iter().next()?;
            Some(ResultRow {
                provider: ChoiceProvider::OpenSubtitles,
                file_id: file.file_id,
                file_name: file.file_name,
                language: entry.attributes.language,
                release: entry
                    .attributes
                    .release
                    .filter(|release| !release.is_empty())
                    .unwrap_or(entry.attributes.feature_details.title),
                year: entry.attributes.feature_details.year,
                downloads: Some(entry.attributes.download_count),
                rating: entry.attributes.ratings,
                uploaded_at: None,
            })
        })
        .collect())
}

fn search_url(
    media_path: Option<&Path>,
    title: &str,
    languages: &str,
) -> Result<Url, SubtitleProviderError> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Enter a title to search for subtitles.".into());
    }
    let languages = service_languages(languages);
    let mut url = Url::parse(&format!("{API_ROOT}subtitles")).map_err(
        SubtitleProviderError::failed("Could not prepare subtitle search"),
    )?;
    {
        // The service redirects requests whose parameters are not in alphabetical order.
        let mut query = url.query_pairs_mut();
        if !languages.is_empty() {
            let languages = languages.into_iter().collect::<Vec<_>>();
            query.append_pair("languages", &languages.join(","));
        }
        if let Some(path) = media_path
            && let Some((hash, size)) = movie_hash(path)?
        {
            query.append_pair("moviebytesize", &size.to_string());
            query.append_pair("moviehash", &hash);
        }
        query.append_pair("query", title);
    }
    Ok(url)
}

/// Preferences hold three-letter codes, while the service knows two-letter ones and
/// separate codes for the variants of Portuguese and Chinese.
fn service_languages(preferred: &str) -> BTreeSet<&'static str> {
    preferred
        .split(',')
        .filter_map(|code| crate::language_token_preferences::two_letter_code(code.trim()))
        .flat_map(|code| match code {
            "pt" => vec!["pt-br", "pt-pt"],
            "zh" => vec!["zh-cn", "zh-tw"],
            code => vec![code],
        })
        .collect()
}

fn search_provider(
    provider: ChoiceProvider,
    credential: &str,
    media_path: Option<&Path>,
    title: &str,
    languages: &str,
) -> Result<Vec<ResultRow>, SubtitleProviderError> {
    match provider {
        ChoiceProvider::OpenSubtitles => search(credential, media_path, title, languages),
        ChoiceProvider::Assrt => crate::assrt_subtitles::search(credential, title).map(|rows| {
            rows.into_iter()
                .map(|row| ResultRow {
                    provider: ChoiceProvider::Assrt,
                    file_id: row.id,
                    file_name: row.file_name,
                    language: row.language,
                    release: row.release,
                    year: None,
                    downloads: None,
                    rating: None,
                    uploaded_at: (!row.upload_time.is_empty()).then_some(row.upload_time),
                })
                .collect()
        }),
    }
}

fn provider_name(provider: Provider) -> &'static str {
    match provider {
        Provider::OpenSubtitles => "OpenSubtitles",
        Provider::Assrt => "Assrt.net",
        Provider::Shooter => "Shooter.cn",
    }
}

pub(crate) fn download(
    api_key: &str,
    file_id: u64,
) -> Result<(String, Vec<u8>), SubtitleProviderError> {
    let key = checked_api_key(api_key)?;
    let url = Url::parse(&format!("{API_ROOT}download")).map_err(SubtitleProviderError::failed(
        "Could not prepare subtitle download",
    ))?;
    let body = serde_json::to_vec(&DownloadRequest { file_id }).map_err(
        SubtitleProviderError::failed("Could not prepare subtitle download"),
    )?;
    let response = request_json(&agent(), &url, &key, &body)?;
    let response: DownloadResponse = serde_json::from_slice(&response).map_err(
        SubtitleProviderError::failed("OpenSubtitles returned invalid download data"),
    )?;
    let download_url = Url::parse(&response.link).map_err(SubtitleProviderError::failed(
        "OpenSubtitles returned an invalid download link",
    ))?;
    if download_url.scheme() != "https"
        || download_url.host_str().is_none_or(|host| {
            !(host == "opensubtitles.com" || host.ends_with(".opensubtitles.com"))
        })
    {
        return Err("OpenSubtitles returned a download link outside its secure service.".into());
    }
    let file_name = safe_file_name(&response.file_name);
    let mut response =
        agent()
            .get(download_url.as_str())
            .call()
            .map_err(SubtitleProviderError::failed(
                "Could not download subtitle file",
            ))?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_SUBTITLE_BYTES)
        .read_to_vec()
        .map_err(SubtitleProviderError::failed(
            "Could not read subtitle file",
        ))?;
    if bytes.is_empty() {
        return Err("OpenSubtitles returned an empty subtitle file.".into());
    }
    Ok((file_name, bytes))
}

struct ResponseBody {
    body: Vec<u8>,
}

fn request(agent: &Agent, url: &Url, api_key: &str) -> Result<ResponseBody, SubtitleProviderError> {
    let mut response = agent
        .get(url.as_str())
        .header("Api-Key", api_key)
        .header("User-Agent", API_USER_AGENT)
        .header("Accept", "application/json")
        .call()
        .map_err(|error| {
            SubtitleProviderError::Api(format_api_error(
                "OpenSubtitles",
                "search",
                error,
                ERROR_OVERRIDES,
            ))
        })?;
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_JSON_BYTES)
        .read_to_vec()
        .map_err(SubtitleProviderError::failed(
            "Could not read OpenSubtitles search results",
        ))?;
    Ok(ResponseBody { body })
}

fn request_json(
    agent: &Agent,
    url: &Url,
    api_key: &str,
    body: &[u8],
) -> Result<Vec<u8>, SubtitleProviderError> {
    let mut response = agent
        .post(url.as_str())
        .header("Api-Key", api_key)
        .header("User-Agent", API_USER_AGENT)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .send(body)
        .map_err(|error| {
            SubtitleProviderError::Api(format_api_error(
                "OpenSubtitles",
                "download request",
                error,
                ERROR_OVERRIDES,
            ))
        })?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_JSON_BYTES)
        .read_to_vec()
        .map_err(SubtitleProviderError::failed(
            "Could not read OpenSubtitles download response",
        ))
}

fn agent() -> Agent {
    http::agent(Duration::from_secs(30))
}

fn checked_api_key(api_key: &str) -> Result<String, SubtitleProviderError> {
    let key = api_key.trim();
    if key.is_empty() || key.len() > 512 || key.chars().any(char::is_control) {
        return Err("Enter a valid OpenSubtitles API key in Settings > Subtitles.".into());
    }
    Ok(key.to_owned())
}

fn movie_hash(path: &Path) -> Result<Option<(String, u64)>, SubtitleProviderError> {
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(SubtitleProviderError::failed(
                "Could not inspect media for subtitle matching",
            )(error));
        }
    };
    let size = file
        .metadata()
        .map_err(SubtitleProviderError::failed(
            "Could not inspect media for subtitle matching",
        ))?
        .len();
    if size < (HASH_CHUNK_BYTES * 2) as u64 {
        return Ok(None);
    }
    let mut sum = size;
    let mut chunk = [0_u8; HASH_CHUNK_BYTES];
    file.read_exact(&mut chunk)
        .map_err(SubtitleProviderError::failed(
            "Could not read media hash data",
        ))?;
    for word in chunk.as_chunks::<8>().0 {
        sum = sum.wrapping_add(u64::from_le_bytes(*word));
    }
    file.seek(SeekFrom::End(-(HASH_CHUNK_BYTES as i64)))
        .map_err(SubtitleProviderError::failed(
            "Could not seek media hash data",
        ))?;
    file.read_exact(&mut chunk)
        .map_err(SubtitleProviderError::failed(
            "Could not read media hash data",
        ))?;
    for word in chunk.as_chunks::<8>().0 {
        sum = sum.wrapping_add(u64::from_le_bytes(*word));
    }
    Ok(Some((format!("{sum:016x}"), size)))
}

#[cfg(test)]
mod provider_tests {
    use super::{
        Provider, SearchResponse, checked_api_key, provider_from_index, provider_index,
        provider_name, safe_file_name, search_url, service_languages,
    };

    #[test]
    fn stream_search_sends_text_and_languages_while_local_search_adds_the_movie_hash() {
        let stream = search_url(None, "Episode One", " spa, ,eng ").unwrap();
        assert_eq!(
            stream.query_pairs().into_owned().collect::<Vec<_>>(),
            [
                ("languages".into(), "en,es".into()),
                ("query".into(), "Episode One".into()),
            ]
        );

        let temporary = riina_test_support::TempDir::new("subtitle-query").unwrap();
        let path = temporary.path().join("episode.mkv");
        std::fs::File::create(&path)
            .unwrap()
            .set_len(131_072)
            .unwrap();
        let local = search_url(Some(&path), "Episode One", "").unwrap();
        assert_eq!(
            local.query_pairs().into_owned().collect::<Vec<_>>(),
            [
                ("moviebytesize".into(), "131072".into()),
                ("moviehash".into(), "0000000000020000".into()),
                ("query".into(), "Episode One".into()),
            ]
        );
    }

    #[test]
    fn preferred_languages_use_the_codes_of_the_service() {
        let codes = |preferred| service_languages(preferred).into_iter().collect::<Vec<_>>();
        assert_eq!(codes("rus,eng,ger,deu,en"), ["de", "en", "ru"]);
        assert_eq!(codes("por,chi"), ["pt-br", "pt-pt", "zh-cn", "zh-tw"]);
        assert!(codes("ace,unknown,").is_empty());
    }

    #[test]
    fn unknown_values_do_not_discard_the_other_results() {
        let response: SearchResponse = serde_json::from_str(
            r#"{"data": [
                {"attributes": {"language": null, "download_count": null, "ratings": null,
                    "release": null, "feature_details": null,
                    "files": [{"file_id": 7, "file_name": null}]}},
                {"attributes": {"files": null}},
                {"attributes": {"language": "en", "feature_details": {"title": null},
                    "files": [{"file_id": 8, "file_name": "a.srt"}]}}
            ]}"#,
        )
        .unwrap();
        let files = response
            .data
            .iter()
            .flat_map(|entry| &entry.attributes.files)
            .map(|file| (file.file_id, file.file_name.as_str()));
        assert!(files.eq([(7, ""), (8, "a.srt")]));
    }

    #[test]
    fn all_online_subtitle_providers_have_stable_selection_indices() {
        for (index, provider) in [Provider::OpenSubtitles, Provider::Assrt, Provider::Shooter]
            .into_iter()
            .enumerate()
        {
            assert_eq!(provider_index(provider), index as i32);
            assert_eq!(provider_from_index(index as i32), provider);
            assert!(!provider_name(provider).is_empty());
        }
        assert_eq!(provider_from_index(-1), Provider::OpenSubtitles);
    }

    #[test]
    fn subtitle_cache_keeps_supported_binary_and_indexed_formats() {
        assert_eq!(safe_file_name("subtitles.sup"), "subtitles.sup");
        assert_eq!(safe_file_name("subtitles.idx"), "subtitles.idx");
        assert_eq!(safe_file_name("subtitles.zip"), "subtitle.srt");
        assert_eq!(safe_file_name(".srt"), "subtitle.srt");
        let long = safe_file_name(&format!("{}.srt", "Фильм ".repeat(60)));
        assert!(long.starts_with("Фильм ") && long.ends_with(".srt") && long.len() <= 184);
    }

    #[test]
    fn open_subtitles_errors_keep_their_text() {
        assert_eq!(
            search_url(None, "  ", "eng").unwrap_err().to_string(),
            "Enter a title to search for subtitles."
        );
        assert_eq!(
            checked_api_key(" ").unwrap_err().to_string(),
            "Enter a valid OpenSubtitles API key in Settings > Subtitles."
        );
    }
}
