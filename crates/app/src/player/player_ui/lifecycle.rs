//! A window may resume only the media session it paused automatically.
use super::media_scope::MediaScope;
use crate::{PlaybackStore, PlayerWindow};
use riina_core::{Command, Phase, Playback, sync::lock};
use riina_mpv::CommandSender;
use riina_ui::{PlayerControlActions, PlayerPreferences};
use slint::ComponentHandle;

#[derive(Clone, Copy)]
pub(crate) enum PauseWhen {
    Inactive,
    Minimized,
}

pub(crate) struct AutomaticPause {
    when: PauseWhen,
    media: Option<MediaScope>,
}

impl AutomaticPause {
    pub(crate) fn new(when: PauseWhen) -> Self {
        Self { when, media: None }
    }

    pub(crate) fn cancel(&mut self) {
        self.media = None;
    }

    pub(crate) fn window_changed(
        &mut self,
        app: &PlayerWindow,
        playback: &PlaybackStore,
        commands: &CommandSender,
        suspended: bool,
    ) {
        let preferences = app.global::<PlayerPreferences>();
        let enabled = match self.when {
            PauseWhen::Inactive => preferences.get_pause_when_inactive(),
            PauseWhen::Minimized => preferences.get_pause_when_minimized(),
        };
        if !enabled {
            self.cancel();
            return;
        }
        let action = {
            let state = lock(playback);
            let media = MediaScope::current(app, &state);
            self.change(media, &state, suspended)
                .map(|paused| (media, paused))
        };
        if let Some((media, paused)) = action {
            if let Err(error) =
                commands.send_for_media(media.generation, Command::SetPaused(paused))
            {
                self.cancel();
                crate::diagnostics::report(app, error);
            } else {
                app.global::<PlayerControlActions>().invoke_activity();
            }
        }
    }

    fn change(
        &mut self,
        current: MediaScope,
        playback: &Playback,
        suspended: bool,
    ) -> Option<bool> {
        if suspended {
            if self.media != Some(current) && playback.phase == Phase::Playing && !playback.paused {
                self.media = Some(current);
                return Some(true);
            }
            return None;
        }
        let owns_pause = self.media.take() == Some(current);
        // Restore can follow pause before the worker publishes the pause observation.
        (owns_pause
            && matches!(
                playback.phase,
                Phase::Playing | Phase::Paused | Phase::Buffering | Phase::Seeking
            ))
        .then_some(false)
    }
}

pub(super) fn install_pause_on_minimize(
    app: &PlayerWindow,
    native_host: Option<slint::Weak<crate::NativeVideoHost>>,
    playback: PlaybackStore,
    commands: CommandSender,
) {
    let weak_app = app.as_weak();
    let pause = std::cell::RefCell::new(AutomaticPause::new(PauseWhen::Minimized));
    let on_minimized = move |minimized: bool| {
        if let Some(app) = weak_app.upgrade() {
            pause
                .borrow_mut()
                .window_changed(&app, &playback, &commands, minimized);
        }
    };
    // The framed owner represents Windows playback. The separate control
    // popup can hide or minimize without changing the player's pause policy.
    if let Some(host) = native_host.and_then(|host| host.upgrade()) {
        host.on_window_minimized_changed(on_minimized);
    } else {
        app.on_window_minimized_changed(on_minimized);
    }
}

#[cfg(test)]
mod tests;
