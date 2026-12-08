//! Select an attached discovery match while the native primary lane is automatic.
use super::{Command, EventRef, Handle, Operation, ReplyKind, WorkerState};
use crate::{MpvPropertyFormat, ffi::event_id};
use riina_core::{
    Phase, Track, TrackKind, media_reference::same_native_path, subtitle_controls::MatchSelection,
};

pub(super) struct Selection {
    generation: u64,
    path: String,
    attachment: Option<u64>,
    check: Option<PolicyCheck>,
}

enum PolicyCheck {
    Reading(u64),
    Automatic,
}

pub(super) fn selection_property(name: &str) -> bool {
    let name = name
        .strip_prefix("options/")
        .or_else(|| name.strip_prefix("file-local-options/"))
        .unwrap_or(name);
    matches!(name, "sid" | "secondary-sid")
}

pub(super) fn changes_selection(command: &[String]) -> bool {
    command
        .get(1)
        .is_some_and(|name| selection_property(name) && super::writes_property(command, name))
        || matches!(command, [verb, _, flags @ ..] if verb == "sub-add"
        && flags.first().is_none_or(|flag| flag == "select"))
}

impl Selection {
    pub(super) fn attached(&mut self, action: &[String], reply: u64) {
        if matches!(action, [verb, path, ..] if verb == "sub-add" && same_native_path(path, &self.path))
        {
            self.attachment = Some(reply);
        }
    }

    fn reads_policy(&self, reply: u64) -> bool {
        matches!(self.check, Some(PolicyCheck::Reading(id)) if id == reply)
    }
}

impl WorkerState {
    pub(super) fn prepare_matched_subtitle(&mut self, command: &Command) {
        let Command::AddMatchedSubtitles {
            generation,
            paths,
            selection: MatchSelection::FirstIfUnselected,
        } = command
        else {
            return;
        };
        if self.can_select_matched_subtitle(*generation) {
            let path = paths.iter().find(|path| {
                !self
                    .playback
                    .tracks
                    .iter()
                    .any(|track| track.selected && matches_path(track, path))
            });
            self.matched_subtitle = path.map(|path| Selection {
                generation: *generation,
                path: path.clone(),
                attachment: None,
                check: None,
            });
        }
    }

    pub(super) fn reject_matched_subtitle(&mut self, reply: u64) {
        if self
            .matched_subtitle
            .as_ref()
            .is_some_and(|pending| pending.attachment == Some(reply))
        {
            self.matched_subtitle = None;
        }
    }

    pub(super) fn finish_matched_subtitle_read(&mut self, event: &EventRef<'_>) -> bool {
        if event.id() != event_id::GET_PROPERTY_REPLY {
            return false;
        }
        let Some(selection) = self
            .matched_subtitle
            .as_mut()
            .filter(|s| s.reads_policy(event.userdata()))
        else {
            return false;
        };
        // An empty observed lane is also how libmpv presents an explicit sid=no.
        if event
            .client_reply()
            .is_ok_and(|value| value.as_str() == Some("auto"))
        {
            selection.check = Some(PolicyCheck::Automatic);
        } else {
            self.matched_subtitle = None;
        }
        true
    }

    pub(super) fn advance_matched_subtitle(&mut self, handle: &Handle) {
        if self.subtitle_reload.is_some() {
            return;
        }
        let Some(mut selection) = self.matched_subtitle.take() else {
            return;
        };
        if !self.can_select_matched_subtitle(selection.generation) {
            return;
        }
        let Some(track) = self
            .playback
            .tracks
            .iter()
            .find(|track| matches_path(track, &selection.path))
        else {
            self.matched_subtitle = Some(selection);
            return;
        };
        if track.selected {
            return;
        }
        match selection.check {
            Some(PolicyCheck::Automatic) => {
                // The automatic selection does not wait for a reply.
                let _ = self.issue(
                    handle,
                    &["set".into(), "sid".into(), track.id.to_string()],
                    ReplyKind::Plain,
                );
            }
            Some(PolicyCheck::Reading(_)) => self.matched_subtitle = Some(selection),
            None => {
                self.next_id += 1;
                let operation = Operation::Read {
                    name: c"options/sid".into(),
                    format: MpvPropertyFormat::Text,
                };
                if handle.request_property(self.next_id, &operation).is_ok() {
                    selection.check = Some(PolicyCheck::Reading(self.next_id));
                    self.matched_subtitle = Some(selection);
                }
            }
        }
    }

    fn can_select_matched_subtitle(&self, generation: u64) -> bool {
        self.accepts_media_intent(generation)
            && self.playback.phase != Phase::Ended
            && !primary_selected(&self.playback.tracks)
    }
}

fn primary_selected(tracks: &[Track]) -> bool {
    tracks
        .iter()
        .any(|track| track.kind == TrackKind::Sub && track.is_primary_selected())
}

fn matches_path(track: &Track, path: &str) -> bool {
    track.kind == TrackKind::Sub
        && track
            .external_filename
            .as_deref()
            .is_some_and(|filename| same_native_path(filename, path))
}
