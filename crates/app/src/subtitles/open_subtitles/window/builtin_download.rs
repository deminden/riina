//! Download selected built-in results and commit one media-scoped attachment.
use super::{Player, Request, SearchState, provider_credential, update_search_status};
use crate::OnlineSubtitlesWindow;
use crate::{
    assrt_subtitles::Download,
    open_subtitles::{ChoiceProvider, ResultRow, download, save_download, save_vobsub},
};
use riina_mpv::CommandSender;
use slint::ComponentHandle;

pub(super) fn install(
    window: &OnlineSubtitlesWindow,
    state: &SearchState,
    owner: Player,
    player: &CommandSender,
) {
    let weak_window = window.as_weak();
    let state = state.clone();
    let sender = player.clone();
    window.on_download_selected(move || {
        let (Some(window), Some(request)) = (weak_window.upgrade(), state.request()) else {
            return;
        };
        if window.get_searching() || window.get_downloading() {
            return;
        }
        let Some(app) = request.check(&owner, &window) else {
            return;
        };
        let selected = state.selection.borrow().indices();
        let selected_rows = {
            let rows = riina_core::sync::lock(&state.rows);
            selected
                .iter()
                .filter_map(|index| rows.get(*index).cloned())
                .collect::<Vec<_>>()
        };
        if selected_rows.is_empty() {
            return;
        }
        let (credential, cached) = provider_credential(&app, request.context.provider);
        let total = selected_rows.len();
        window.set_downloading(true);
        update_search_status(
            &app,
            &window,
            window.invoke_downloading_message(i32::try_from(total).unwrap_or(i32::MAX)),
        );
        let weak_window = window.as_weak();
        let owner = owner.clone();
        let sender = sender.clone();
        let started = crate::background::spawn_named("riina-subtitle-download", move || {
            let current = || {
                request.active()
                    && request
                        .context
                        .media
                        .is_observed(&riina_core::sync::lock(&owner.playback))
            };
            if !request.active() {
                return;
            }
            let secret = credential.resolve(cached).map_err(String::from);
            let mut paths = Vec::with_capacity(total);
            let mut completed = 0;
            let mut failure = None;
            for (index, row) in selected_rows.iter().enumerate() {
                if !current() {
                    break;
                }
                let result = match &secret {
                    Ok(secret) => download_row(row, secret, &current),
                    Err(error) => Err(error.clone()),
                };
                match result {
                    Ok(files) => {
                        completed += 1;
                        paths.extend(files);
                    }
                    Err(error) => {
                        failure = Some(format!("Subtitle {} of {total}: {error}", index + 1));
                        break;
                    }
                }
            }
            let batch = Downloads {
                paths,
                total,
                completed,
                failure,
            };
            // Fails only after the event loop has closed, when the update has no recipient.
            let _ = crate::background::to_ui(weak_window, move |window| {
                batch.finish(&window, &request, &owner, &sender);
            });
        });
        if let Err(error) = started {
            window.set_downloading(false);
            update_search_status(
                &app,
                &window,
                format!("Could not start subtitle download: {error}").into(),
            );
        }
    });
}

struct Downloads {
    paths: Vec<String>,
    total: usize,
    completed: usize,
    failure: Option<String>,
}

impl Downloads {
    fn finish(
        self,
        window: &OnlineSubtitlesWindow,
        request: &Request,
        owner: &Player,
        sender: &CommandSender,
    ) {
        if !request.active() {
            return;
        }
        window.set_downloading(false);
        let Some(app) = request.check(owner, window) else {
            return;
        };
        let count = self.paths.len();
        if count != 0
            && let Err(error) = request.context.media.attach(sender, self.paths)
        {
            update_search_status(
                &app,
                window,
                format!("Could not load downloaded subtitles: {error}").into(),
            );
            return;
        }
        if let Some(error) = self.failure {
            let total = self.total;
            let completed = self.completed;
            update_search_status(
                &app,
                window,
                format!(
                    "Queued {count} subtitle tracks from {completed} of {total} results. {error}"
                )
                .into(),
            );
            return;
        }
        crate::diagnostics::notice(
            &app,
            window.invoke_queued_message(i32::try_from(count).unwrap_or(i32::MAX)),
        );
        // A window that is already closing has nothing left to hide.
        let _ = window.hide();
    }
}

fn download_row(
    row: &ResultRow,
    credential: &str,
    current: &impl Fn() -> bool,
) -> Result<Vec<String>, String> {
    let files = match row.provider {
        ChoiceProvider::OpenSubtitles => {
            let (name, data) = download(credential, row.file_id)?;
            vec![Download::Single { name, data }]
        }
        ChoiceProvider::Assrt => {
            crate::assrt_subtitles::download(credential, row.file_id, current)?
        }
    };
    if !current() {
        return Err("The subtitle download was cancelled.".into());
    }
    files
        .into_iter()
        .map(|file| {
            let path = match file {
                Download::Single { name, data } => save_download(&name, &data),
                Download::VobSub {
                    name,
                    index,
                    packets,
                } => save_vobsub(&name, &index, &packets),
            }?;
            path.into_os_string()
                .into_string()
                .map_err(|_| "The subtitle cache path contains invalid Unicode".into())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_downloads_never_attach_to_replacement_media_or_update_a_reopened_search()
    -> Result<(), slint::PlatformError> {
        use super::super::{SearchContext, media::Media};
        use crate::PlayerWindow;
        use riina_core::{Command, Phase, Playback, sync::lock};
        use std::sync::{Arc, Mutex, mpsc::TryRecvError};

        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        let window = OnlineSubtitlesWindow::new()?;
        let playback = Playback {
            generation: 7,
            phase: Phase::Paused,
            ..Default::default()
        };
        let search = SearchState::default();
        let owner = Player {
            app: app.as_weak(),
            playback: Arc::new(Mutex::new(Arc::new(playback.clone()))),
        };
        *search.context.borrow_mut() = Some(SearchContext {
            media: Media::capture(&app, &playback).unwrap(),
            media_path: Some("episode.mkv".into()),
            languages: String::new(),
            provider: ChoiceProvider::OpenSubtitles,
        });
        let request = search.request().unwrap();
        let (sender, engine) = CommandSender::recording(4);
        let batch = || Downloads {
            paths: vec!["download.srt".into()],
            total: 1,
            completed: 1,
            failure: None,
        };

        app.set_media_request_generation(1);
        batch().finish(&window, &request, &owner, &sender);
        assert_eq!(engine.commands.try_recv(), Err(TryRecvError::Empty));
        app.set_media_request_generation(0);
        Arc::make_mut(&mut lock(&owner.playback)).generation = 8;
        batch().finish(&window, &request, &owner, &sender);
        assert_eq!(engine.commands.try_recv(), Err(TryRecvError::Empty));
        Arc::make_mut(&mut lock(&owner.playback)).generation = 7;
        batch().finish(&window, &request, &owner, &sender);
        assert_eq!(
            engine.commands.try_recv(),
            Ok(Command::AddSubtitlesForMedia {
                generation: 7,
                paths: vec!["download.srt".into()],
            })
        );

        search.retire(&window);
        window.set_downloading(true);
        batch().finish(&window, &request, &owner, &sender);
        assert!(window.get_downloading());
        assert_eq!(engine.commands.try_recv(), Err(TryRecvError::Empty));
        Ok(())
    }
}
