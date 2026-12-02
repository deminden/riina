//! Derive provider input from the loaded media without forwarding stream addresses.
use super::{ChoiceProvider, media::Media};
use crate::PlayerWindow;
use percent_encoding::percent_decode_str;
use riina_core::{Playback, PlaylistEntry, online_subtitles::Provider};
use std::path::{Path, PathBuf};
use url::Url;

pub(super) enum Source {
    Choice {
        media: Media,
        path: Option<PathBuf>,
        query: String,
        provider: ChoiceProvider,
    },
    Shooter {
        media: Media,
        path: PathBuf,
    },
}

impl Source {
    pub(super) fn for_media(
        app: &PlayerWindow,
        state: &Playback,
        provider: Provider,
    ) -> Result<Self, &'static str> {
        let no_media = "Open media before searching for subtitles";
        let media = Media::capture(app, state).ok_or(no_media)?;
        let entry = current_entry(state).ok_or(no_media)?;
        let reference = entry.filename.as_str();
        let path = local_path(reference);
        let Some(provider) = ChoiceProvider::for_provider(provider) else {
            let path = path.ok_or("Shooter.cn requires a local media file.")?;
            return Ok(Self::Shooter { media, path });
        };

        let recorded_title = entry
            .title
            .as_deref()
            .filter(|title| !title.trim().is_empty());
        let query = if let Some(path) = path.as_deref() {
            recorded_title
                .or_else(|| stem(path))
                .unwrap_or_default()
                .to_owned()
        } else {
            stream_query(provider, reference, &state.title, recorded_title)
        };
        Ok(Self::Choice {
            media,
            path,
            query,
            provider,
        })
    }
}

pub(super) fn current_entry(state: &Playback) -> Option<&PlaylistEntry> {
    state.active_playlist_item()
}

pub(super) fn has_local_media(state: &Playback) -> bool {
    current_entry(state).is_some_and(|entry| local_path(&entry.filename).is_some())
}

pub(super) fn local_path(reference: &str) -> Option<PathBuf> {
    if reference == "-" {
        return None;
    }
    crate::file_actions::local_media_path(reference)
}

fn stream_query(
    provider: ChoiceProvider,
    reference: &str,
    observed_title: &str,
    recorded_title: Option<&str>,
) -> String {
    let url = Url::parse(reference).ok();
    let title = [Some(observed_title), recorded_title]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|title| {
            *title != reference
                && is_stream_title(title)
                && !url.as_ref().is_some_and(|url| copies_address(title, url))
        });
    let filename = || {
        let segment = url.as_ref()?.path_segments()?.next_back()?;
        let decoded = percent_decode_str(segment).decode_utf8().ok()?;
        let leaf = decoded.split(['?', '#']).next()?.trim();
        if leaf.contains(['/', '\\']) || !is_stream_title(leaf) {
            return None;
        }
        stem(Path::new(leaf)).map(str::to_owned)
    };
    match provider {
        ChoiceProvider::OpenSubtitles => title.map(str::to_owned).or_else(filename),
        ChoiceProvider::Assrt => filename().or_else(|| title.map(str::to_owned)),
    }
    .unwrap_or_default()
}

fn stem(path: &Path) -> Option<&str> {
    path.file_stem().and_then(|stem| stem.to_str())
}

pub(super) fn is_stream_title(value: &str) -> bool {
    let value = percent_decode_str(value.trim()).decode_utf8_lossy();
    !value.is_empty()
        && !value.contains("://")
        && !value.starts_with(['/', '\\'])
        && !value.chars().any(char::is_control)
        && !Url::parse(&value).is_ok_and(|url| url.has_host())
}

fn copies_address(title: &str, url: &Url) -> bool {
    // mpv can supply a transport-derived fallback in place of a media title.
    let decoded = percent_decode_str(title).decode_utf8_lossy();
    url.host_str()
        .is_some_and(|host| decoded.to_ascii_lowercase().contains(host))
        || url
            .query()
            .filter(|query| !query.is_empty())
            .is_some_and(|query| {
                let query = percent_decode_str(query).decode_utf8_lossy();
                decoded
                    .split_once('?')
                    .is_some_and(|(_, tail)| tail.starts_with(query.as_ref()))
            })
        || url
            .fragment()
            .filter(|fragment| !fragment.is_empty())
            .is_some_and(|fragment| {
                let fragment = percent_decode_str(fragment).decode_utf8_lossy();
                decoded
                    .split_once('#')
                    .is_some_and(|(_, tail)| tail == fragment)
            })
}

#[cfg(test)]
mod tests;
