//! Present the active catalog without changing the player's selected tracks.
use crate::platform::language::TrackLabels;
use riina_core::{Track, TrackKind};
use riina_ui::InspectorText;
use slint::SharedString;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Identity {
    pub(super) kind: TrackKind,
    pub(super) id: i64,
}

impl From<&Track> for Identity {
    fn from(track: &Track) -> Self {
        Self {
            kind: track.kind,
            id: track.id,
        }
    }
}

pub(super) fn ordered(tracks: &[Track]) -> Vec<(usize, &Track)> {
    let mut displayed: Vec<_> = tracks.iter().enumerate().collect();
    displayed.sort_by_key(|(_, track)| match track.kind {
        TrackKind::Video => 0,
        TrackKind::Audio => 1,
        TrackKind::Sub => 2,
    });
    displayed
}

pub(super) fn label(track: &Track, labels: &TrackLabels) -> String {
    format!(
        "{} {} — {}",
        labels.kind(track.kind),
        track.id,
        labels.title(track)
    )
}

pub(super) fn details(
    track: &Track,
    text: &InspectorText<'_>,
) -> Vec<(SharedString, Option<String>)> {
    let flag = |value| {
        let label = if value {
            text.get_yes_label()
        } else {
            text.get_no_label()
        };
        Some(label.to_string())
    };
    let language = track.lang.as_deref().map(|identifier| {
        let name =
            crate::platform::language::LanguageNames::current().display_name(Some(identifier));
        if name.is_empty() {
            identifier.into()
        } else {
            name
        }
    });
    vec![
        (text.get_track_id_label(), Some(track.id.to_string())),
        (text.get_title_label(), track.title.clone()),
        (text.get_language_label(), language),
        (text.get_codec_label(), track.codec.clone()),
        (text.get_default_label(), flag(track.is_default)),
        (text.get_forced_label(), flag(track.forced)),
        (text.get_selected_label(), flag(track.selected)),
        (text.get_external_label(), flag(track.external)),
        (
            text.get_external_file_label(),
            track.external_filename.clone(),
        ),
        (
            text.get_frame_rate_label(),
            track.frame_rate.map(|value| format!("{value:.3} fps")),
        ),
        (
            text.get_channels_label(),
            track
                .channel_layout
                .clone()
                .or_else(|| track.channels.map(|value| value.to_string())),
        ),
        (
            text.get_sample_rate_label(),
            track.sample_rate.map(|value| format!("{value} Hz")),
        ),
    ]
}
