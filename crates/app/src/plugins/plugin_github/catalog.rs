//! Read the public catalog used by the pinned IINA store and GitHub repository details.

use super::standardize_repository;
use crate::http::{RequestPolicy, agent_config, format_api_error};
use crate::plugin_packages::PluginPackageError;
use serde::Deserialize;
use std::{collections::HashSet, io::Cursor, time::Duration};
use ureq::Agent;
use url::Url;

const COMMUNITY_URL: &str =
    "https://raw.githubusercontent.com/iina/iina/refs/heads/develop/plugins.json";
const CATALOG_LIMIT: u64 = 512 * 1024;
const AVATAR_LIMIT: u64 = 256 * 1024;

#[derive(Clone, Deserialize)]
pub(crate) struct Entry {
    #[serde(rename = "id")]
    pub(crate) identifier: String,
    pub(crate) name: String,
    #[serde(rename = "desc")]
    pub(crate) description: String,
    #[serde(rename = "url")]
    pub(crate) website: String,
}

pub(crate) fn official() -> Vec<Entry> {
    [
        ("io.iina.ytdl", "Online Media", "plugin-online-media", "Play online media with the IINA plugin for yt-dlp. Enabling it replaces the built-in extractor."),
        ("io.iina.user-script", "Userscript", "plugin-userscript", "Add user scripts to the player."),
        ("io.iina.opensub", "Online Subtitles", "plugin-opensub", "Search for subtitles with the official OpenSubtitles plugin."),
    ]
    .into_iter()
    .map(|(identifier, name, repository, description)| Entry {
        identifier: identifier.into(),
        name: name.into(),
        description: description.into(),
        website: format!("https://github.com/iina/{repository}"),
    })
    .collect()
}

impl Entry {
    pub(crate) fn repository(&self) -> Option<crate::plugin_github::GitHubRepository> {
        standardize_repository(&self.website).ok()
    }
}

pub(crate) fn community() -> Result<Vec<Entry>, PluginPackageError> {
    let bytes = read(&agent(), COMMUNITY_URL, CATALOG_LIMIT)?;
    parse_community(&bytes)
}

fn parse_community(bytes: &[u8]) -> Result<Vec<Entry>, PluginPackageError> {
    let raw: Vec<Entry> =
        serde_json::from_slice(bytes).map_err(|error| PluginPackageError::InvalidCatalog {
            what: "community plugin catalog",
            detail: error.to_string(),
        })?;
    let mut ids: HashSet<_> = official()
        .into_iter()
        .map(|entry| entry.identifier)
        .collect();
    Ok(raw
        .into_iter()
        .filter(|entry| {
            !entry.identifier.trim().is_empty()
                && !entry.name.trim().is_empty()
                && Url::parse(&entry.website).is_ok_and(|url| {
                    url.scheme() == "https"
                        && url.host_str().is_some()
                        && url.username().is_empty()
                        && url.password().is_none()
                })
                && ids.insert(entry.identifier.clone())
        })
        .collect())
}

#[derive(Deserialize)]
pub(crate) struct Repository {
    pub(crate) full_name: String,
    pub(crate) description: Option<String>,
    pub(crate) stargazers_count: u64,
    pub(crate) forks_count: u64,
    pub(crate) open_issues_count: u64,
    pub(crate) language: Option<String>,
    pub(crate) updated_at: String,
    pub(crate) pushed_at: Option<String>,
    owner: Owner,
}

#[derive(Deserialize)]
struct Owner {
    avatar_url: String,
}

pub(crate) fn repository(owner: &str, name: &str) -> Result<Repository, PluginPackageError> {
    let url = format!("https://api.github.com/repos/{owner}/{name}");
    let bytes = read(&agent(), &url, CATALOG_LIMIT)?;
    serde_json::from_slice(&bytes).map_err(|error| PluginPackageError::InvalidCatalog {
        what: "repository details",
        detail: error.to_string(),
    })
}

impl Repository {
    pub(crate) fn avatar_url(&self) -> Option<Url> {
        let url = Url::parse(&self.owner.avatar_url).ok()?;
        (url.scheme() == "https"
            && url.host_str() == Some("avatars.githubusercontent.com")
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none())
        .then_some(url)
    }
}

pub(crate) fn avatar(url: &Url) -> Option<image::RgbaImage> {
    let bytes = read(&agent(), url.as_str(), AVATAR_LIMIT).ok()?;
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(8 * 1024 * 1024);
    reader.limits(limits);
    Some(reader.decode().ok()?.thumbnail(72, 72).into_rgba8())
}

fn agent() -> Agent {
    agent_config(Duration::from_secs(8), RequestPolicy::HttpsWithoutRedirects).new_agent()
}

fn read(agent: &Agent, url: &str, limit: u64) -> Result<Vec<u8>, PluginPackageError> {
    agent
        .get(url)
        .header("Accept", "*/*")
        .call()
        .map_err(|error| {
            PluginPackageError::Service(format_api_error(
                "GitHub",
                "request",
                error,
                &[
                    (403, "GitHub denied the request or limited its rate."),
                    (404, "GitHub could not find this listing or repository."),
                    (429, "GitHub limited the request rate. Try again later."),
                ],
            ))
        })?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(PluginPackageError::failed("read the GitHub response"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn community_keeps_github_and_website_only_entries_in_catalog_order() {
        let entries = parse_community(br#"[
            {"id":"io.iina.ytdl","name":"Duplicate official","url":"https://github.com/x/y","desc":""},
            {"id":"org.test.one","name":"One","url":"https://github.com/owner/example.plugin","desc":"Example"},
            {"id":"org.test.two","name":"Two","url":"https://example.org/plugins/two","desc":""},
            {"id":"org.test.one","name":"Duplicate","url":"https://github.com/x/y","desc":""},
            {"id":"org.test.three","name":"Other","url":"file:///tmp/other","desc":""}
        ]"#).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].identifier, "org.test.one");
        assert_eq!(
            entries[0].repository(),
            Some(crate::plugin_github::GitHubRepository {
                owner: "owner".into(),
                name: "example.plugin".into(),
            })
        );
        assert_eq!(entries[1].identifier, "org.test.two");
        assert_eq!(entries[1].repository(), None);
        assert!(parse_community(b"{}").is_err());
    }

    #[test]
    fn repository_addresses_keep_dots_without_allowing_extra_paths() {
        for input in [
            "owner/plugin.name",
            " https://github.com/owner/plugin.name/ ",
        ] {
            assert_eq!(
                standardize_repository(input).unwrap(),
                crate::plugin_github::GitHubRepository {
                    owner: "owner".into(),
                    name: "plugin.name".into(),
                }
            );
        }
        for input in [
            "owner/..",
            "owner/repo/archive",
            "https://github.com/owner/repo?ref=main",
            "https://github.com@other.example/owner/repo",
            "http://github.com/owner/repo",
        ] {
            assert!(standardize_repository(input).is_err(), "{input}");
        }
    }
}
