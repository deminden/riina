//! Bounded Assrt subtitle search and safe subtitle-file retrieval.

mod files;

use crate::subtitles::SubtitleProviderError;
use crate::{
    http::{RequestPolicy, agent_config},
    open_subtitles::MAX_SUBTITLE_BYTES,
};
pub(crate) use files::Download;
use files::Files;
use serde::Deserialize;
use std::{collections::BTreeMap, time::Duration};
use ureq::Agent;
use url::Url;

const API_ROOT: &str = "https://api.assrt.net/v1/";
const MAX_RESPONSE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_RESULTS: usize = 15;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResultRow {
    pub(crate) id: u64,
    pub(crate) file_name: String,
    pub(crate) language: String,
    pub(crate) release: String,
    pub(crate) upload_time: String,
}

#[derive(Deserialize)]
struct SearchEnvelope {
    status: i64,
    #[serde(default)]
    sub: SearchBucket,
}

#[derive(Default, Deserialize)]
struct SearchBucket {
    #[serde(default, deserialize_with = "deserialize_empty_or_vec")]
    subs: Vec<SearchEntry>,
}

#[derive(Default, Deserialize)]
struct SearchEntry {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    native_name: String,
    #[serde(default)]
    videoname: String,
    #[serde(default)]
    subtype: String,
    #[serde(default)]
    upload_time: String,
    #[serde(default)]
    release_site: String,
    #[serde(default)]
    lang: Language,
}

#[derive(Default, Deserialize)]
struct Language {
    #[serde(default)]
    desc: String,
}

#[derive(Deserialize)]
struct DetailEnvelope {
    status: i64,
    #[serde(default)]
    sub: DetailBucket,
}

#[derive(Default, Deserialize)]
struct DetailBucket {
    #[serde(default, deserialize_with = "deserialize_empty_or_vec")]
    subs: Vec<DetailEntry>,
}

#[derive(Default, Deserialize)]
struct DetailEntry {
    #[serde(default)]
    filelist: Option<Vec<DetailFile>>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    filename: String,
}

#[derive(Default, Deserialize)]
struct DetailFile {
    #[serde(default)]
    url: String,
    #[serde(default, rename = "f")]
    file_name: String,
}

pub(crate) fn search(token: &str, query: &str) -> Result<Vec<ResultRow>, SubtitleProviderError> {
    let token = checked_token(token)?;
    let query = query.trim();
    if query.chars().count() < 3 {
        return Err("Assrt subtitle searches need at least three characters.".into());
    }
    let mut url = Url::parse(&format!("{API_ROOT}sub/search")).map_err(
        SubtitleProviderError::failed("Could not prepare Assrt search"),
    )?;
    url.query_pairs_mut()
        .append_pair("q", query)
        .append_pair("cnt", &MAX_RESULTS.to_string());
    let response = request(&agent(), &url, token)?;
    let envelope: SearchEnvelope = serde_json::from_slice(&response).map_err(
        SubtitleProviderError::failed("Assrt returned invalid search data"),
    )?;
    check_status(envelope.status)?;
    Ok(envelope
        .sub
        .subs
        .into_iter()
        .filter(|entry| entry.id > 0)
        .take(MAX_RESULTS)
        .map(|entry| ResultRow {
            id: entry.id,
            file_name: nonempty(entry.native_name, entry.videoname),
            language: entry.lang.desc,
            release: [entry.subtype, entry.release_site]
                .into_iter()
                .filter(|value| !value.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            upload_time: entry.upload_time,
        })
        .collect())
}

pub(crate) fn download(
    token: &str,
    id: u64,
    current: impl Fn() -> bool,
) -> Result<Vec<Download>, SubtitleProviderError> {
    let token = checked_token(token)?;
    if id == 0 {
        return Err("Assrt returned an invalid subtitle ID.".into());
    }
    let mut url = Url::parse(&format!("{API_ROOT}sub/detail")).map_err(
        SubtitleProviderError::failed("Could not prepare Assrt download"),
    )?;
    url.query_pairs_mut().append_pair("id", &id.to_string());
    let agent = agent();
    let response = request(&agent, &url, token)?;
    let sources = detail_sources(&response)?;
    let mut files = Files::default();
    for (name, url) in sources {
        if !current() {
            return Err("The subtitle download was cancelled.".into());
        }
        files.add(&name, download_payload(&agent, &url)?)?;
    }
    files.finish()
}

fn detail_sources(response: &[u8]) -> Result<Vec<(String, Url)>, SubtitleProviderError> {
    let envelope: DetailEnvelope = serde_json::from_slice(response).map_err(
        SubtitleProviderError::failed("Assrt returned invalid subtitle details"),
    )?;
    check_status(envelope.status)?;
    let [detail]: [DetailEntry; 1] = envelope
        .sub
        .subs
        .try_into()
        .map_err(|_| "Assrt did not return one subtitle detail record.")?;
    let mut files = detail.filelist.unwrap_or_default();
    files.retain(|file| files::supported_payload(&file.file_name) && !file.url.is_empty());
    if files.is_empty() && files::supported_payload(&detail.filename) && !detail.url.is_empty() {
        files.push(DetailFile {
            url: detail.url,
            file_name: detail.filename,
        });
    }
    if files.is_empty() || files.len() > files::MAX_ENTRIES {
        return Err(
            "Assrt did not provide a supported set of subtitle files or ZIP archives.".into(),
        );
    }
    files
        .into_iter()
        .map(|file| Ok((file.file_name, checked_download_url(&file.url)?)))
        .collect()
}

fn download_payload(agent: &Agent, url: &Url) -> Result<Vec<u8>, SubtitleProviderError> {
    let mut response = agent
        .get(url.as_str())
        .call()
        .map_err(SubtitleProviderError::failed(
            "Could not download the Assrt subtitle",
        ))?;
    if response.status().is_redirection() {
        return Err("Assrt returned a redirect for its subtitle file; it was not followed.".into());
    }
    response
        .body_mut()
        .with_config()
        .limit(MAX_SUBTITLE_BYTES)
        .read_to_vec()
        .map_err(SubtitleProviderError::failed(
            "Could not read the Assrt subtitle",
        ))
}

fn checked_token(token: &str) -> Result<&str, SubtitleProviderError> {
    let token = token.trim();
    if token.len() != 32 || !token.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return Err("Enter a valid 32-character Assrt token in Settings > Subtitles.".into());
    }
    Ok(token)
}

fn request(agent: &Agent, url: &Url, token: &str) -> Result<Vec<u8>, SubtitleProviderError> {
    let mut response = agent
        .get(url.as_str())
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(SubtitleProviderError::failed("Could not contact Assrt"))?;
    if response.status().is_redirection() {
        return Err("Assrt redirected its API request; the redirect was not followed.".into());
    }
    response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_vec()
        .map_err(SubtitleProviderError::failed(
            "Could not read Assrt's response",
        ))
}

fn agent() -> Agent {
    agent_config(
        Duration::from_secs(15),
        RequestPolicy::HttpsWithoutRedirects,
    )
    .new_agent()
}

fn checked_download_url(raw: &str) -> Result<Url, SubtitleProviderError> {
    let mut url = Url::parse(raw).map_err(SubtitleProviderError::failed(
        "Assrt returned an invalid download URL",
    ))?;
    let host = url
        .host_str()
        .ok_or("Assrt returned a download URL without a host.")?;
    if url.scheme() == "http" && (host == "assrt.net" || host.ends_with(".assrt.net")) {
        url.set_scheme("https")
            .map_err(|()| "Assrt's download URL could not be secured.")?;
    }
    let host = url.host_str().unwrap_or_default();
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || !(host == "assrt.net"
            || host.ends_with(".assrt.net")
            || host == "makedie.me"
            || host.ends_with(".makedie.me"))
    {
        return Err("Assrt returned a download URL outside its secure service.".into());
    }
    Ok(url)
}

fn check_status(status: i64) -> Result<(), SubtitleProviderError> {
    match status {
        0 => Ok(()),
        101 => Err("Assrt needs a longer search phrase.".into()),
        20001 => Err("Assrt rejected the API token. Check it in Subtitles settings.".into()),
        20900 => Err("Assrt no longer has that subtitle.".into()),
        30900 => Err("Assrt's request quota has been reached. Try again later.".into()),
        code => Err(SubtitleProviderError::Status(code)),
    }
}

fn nonempty(value: String, fallback: String) -> String {
    if value.trim().is_empty() {
        fallback
    } else {
        value
    }
}

fn deserialize_empty_or_vec<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entries<T> {
        List(Vec<T>),
        EmptyObject(BTreeMap<String, serde::de::IgnoredAny>),
    }

    match Entries::deserialize(deserializer)? {
        Entries::List(entries) => Ok(entries),
        Entries::EmptyObject(object) if object.is_empty() => Ok(Vec::new()),
        Entries::EmptyObject(_) => Err(serde::de::Error::custom("expected an empty object")),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        SearchEnvelope, check_status, checked_download_url, checked_token, detail_sources, search,
    };

    #[test]
    fn parses_assrt_search_fields_and_partial_language_data() {
        let parsed: SearchEnvelope = serde_json::from_str(
            r#"{"status":0,"sub":{"subs":[{"id":123456,"native_name":"Movie","videoname":"Movie.1080p","subtype":"Subrip(srt)","upload_time":"2025-01-02","release_site":"Fansub","vote_score":8,"lang":{"desc":"English"}},{"id":123457,"native_name":"No language"}]}}"#,
        )
        .unwrap();
        assert_eq!(parsed.status, 0);
        assert_eq!(parsed.sub.subs[0].videoname, "Movie.1080p");
        assert_eq!(parsed.sub.subs[0].lang.desc, "English");
        assert_eq!(parsed.sub.subs[1].lang.desc, "");
    }

    #[test]
    fn accepts_assrt_empty_object_for_no_results() {
        let parsed: SearchEnvelope =
            serde_json::from_str(r#"{"status":0,"sub":{"subs":{}}}"#).unwrap();
        assert!(parsed.sub.subs.is_empty());
    }

    #[test]
    fn resolves_all_detail_members_or_the_direct_file() {
        let members = detail_sources(
            br#"{"status":0,"sub":{"subs":[{
            "filename":"movie.zip","url":"https://file0.assrt.net/movie.zip",
            "filelist":[{"url":"https://file0.assrt.net/movie.srt","f":"movie.srt"},
               {"url":"https://file0.assrt.net/readme.txt","f":"readme.txt"},
               {"url":"http://file0.assrt.net/movie.ass","f":"movie.ass"}]
        }]}}"#,
        )
        .unwrap();
        assert_eq!(members.len(), 2);
        assert_eq!(members[0].0, "movie.srt");
        assert_eq!(members[1].0, "movie.ass");
        assert_eq!(members[1].1.scheme(), "https");

        let direct = detail_sources(
            br#"{"status":0,"sub":{"subs":[{
            "filename":"movie.zip","url":"https://file0.assrt.net/movie.zip","filelist":null
        }]}}"#,
        )
        .unwrap();
        assert_eq!(direct.len(), 1);
        assert_eq!(direct[0].0, "movie.zip");
        assert!(detail_sources(br#"{"sub":{"subs":{}}}"#).is_err());
    }

    #[test]
    fn maps_assrt_service_errors_to_recoverable_messages() {
        assert!(check_status(0).is_ok());
        assert!(
            check_status(20001)
                .unwrap_err()
                .to_string()
                .contains("token")
        );
        assert!(
            check_status(30900)
                .unwrap_err()
                .to_string()
                .contains("quota")
        );
    }

    #[test]
    fn accepts_only_a_32_character_ascii_alphanumeric_token() {
        assert!(super::checked_token("0123456789ABCDEFGHIJKLMNOPQRSTUV").is_ok());
        assert!(super::checked_token("too-short").is_err());
        assert!(super::checked_token("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa!").is_err());
    }

    #[test]
    fn download_urls_are_https_and_confined_to_assrt_domains() {
        let url = checked_download_url("http://file0.assrt.net/download/1/movie.srt").unwrap();
        assert_eq!(url.scheme(), "https");
        assert!(checked_download_url("https://example.com/movie.srt").is_err());
        assert!(checked_download_url("http://assrt.net.evil.example/movie.srt").is_err());
        assert!(checked_download_url("https://viewer@file0.assrt.net/movie.srt").is_err());
    }

    #[test]
    fn assrt_errors_keep_their_text() {
        let token = "0123456789abcdef0123456789ABCDEF";
        let messages = [
            (check_status(101), "Assrt needs a longer search phrase."),
            (
                check_status(20001),
                "Assrt rejected the API token. Check it in Subtitles settings.",
            ),
            (check_status(20900), "Assrt no longer has that subtitle."),
            (
                check_status(30900),
                "Assrt's request quota has been reached. Try again later.",
            ),
            (check_status(7), "Assrt returned error 7."),
            (
                checked_token("short").map(|_| ()),
                "Enter a valid 32-character Assrt token in Settings > Subtitles.",
            ),
            (
                search(token, " ab ").map(|_| ()),
                "Assrt subtitle searches need at least three characters.",
            ),
            (
                checked_download_url("mailto:someone").map(|_| ()),
                "Assrt returned a download URL without a host.",
            ),
            (
                checked_download_url("https://example.com/a.srt").map(|_| ()),
                "Assrt returned a download URL outside its secure service.",
            ),
            (
                checked_download_url("not a url").map(|_| ()),
                "Assrt returned an invalid download URL: relative URL without a base",
            ),
        ];
        for (result, message) in messages {
            assert_eq!(result.unwrap_err().to_string(), message);
        }
    }
}
