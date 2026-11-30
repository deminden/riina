//! Complete playback policy commands before libmpv starts the next entry.
use super::{Handle, WorkerState};
use crate::{ffi::end_reason, pending::ReplyKind, record_notice};
use riina_core::NoticeSeverity;

pub(super) const HOOK_SLOT: u64 = u64::MAX - 1;

#[derive(Default)]
pub(super) struct EndHook {
    pub(super) installed: bool,
    pause_armed: bool,
    command_and_hook: Option<(u64, u64)>,
}

impl EndHook {
    pub(super) fn disarm_pause(&mut self) {
        self.pause_armed = false;
    }
}

impl WorkerState {
    pub(super) fn install_playlist_end_hook(&mut self, handle: &Handle) {
        if self.playlist_end.installed {
            return;
        }
        match handle.add_hook(HOOK_SLOT, c"on_after_end_file", -10) {
            Ok(()) => self.playlist_end.installed = true,
            Err(error) => {
                record_notice(
                    &mut self.playback,
                    NoticeSeverity::Warning,
                    error.to_string(),
                );
            }
        }
    }

    pub(super) fn arm_end_pause(&mut self, reason: i32) {
        // STOP also covers manual navigation and replacement. Those commands
        // already specify their own pause policy, as do redirected opens.
        self.playlist_end.pause_armed = self.playlist_end.installed
            && matches!(reason, end_reason::EOF | end_reason::ERROR)
            && self.playback.pause_when_open
            && !self.pending.values().any(|command| command.changes_media);
    }

    pub(super) fn after_playlist_end(&mut self, handle: &Handle, hook: u64) {
        let pause =
            std::mem::take(&mut self.playlist_end.pause_armed) && self.playback.pause_when_open;
        let actions: &[&[&str]] = if self.playlist_shuffle.take_expanded_initial_playlist() {
            // Shuffle after the transfer so the main playlist owns the original
            // order. The hook holds the first child until its new index is set.
            &[&["playlist-shuffle"], &["playlist-play-index", "0"]]
        } else if pause {
            &[&["set", "pause", "yes"]]
        } else {
            &[]
        };
        for action in actions {
            let args: Vec<_> = action.iter().map(|arg| (*arg).to_owned()).collect();
            match self.issue(handle, &args, ReplyKind::Plain) {
                Ok(()) => {
                    self.playlist_end.command_and_hook = Some((self.next_id, hook));
                }
                Err(error) => {
                    record_notice(&mut self.playback, NoticeSeverity::Error, error);
                    break;
                }
            }
        }
        if self.playlist_end.command_and_hook.is_none() {
            handle.continue_hook(hook);
        }
    }

    pub(super) fn finish_playlist_end_action(&mut self, handle: &Handle, command: u64) {
        if self
            .playlist_end
            .command_and_hook
            .is_some_and(|(id, _)| id == command)
        {
            self.release_playlist_end_hook(handle);
        }
    }

    pub(super) fn release_playlist_end_hook(&mut self, handle: &Handle) {
        self.playlist_end.disarm_pause();
        if let Some((_, hook)) = self.playlist_end.command_and_hook.take() {
            handle.continue_hook(hook);
        }
    }
}
