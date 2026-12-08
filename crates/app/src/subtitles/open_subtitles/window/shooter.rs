//! Shooter.cn returns content matches ready to attach to the requesting player.
use super::{Player, media::Media};
use crate::{PlaybackStore, PlayerWindow, open_subtitles::save_download, shooter_subtitles};
use riina_core::sync::lock;
use riina_mpv::CommandSender;
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone, Default)]
pub(super) struct Search(Rc<RefCell<Option<Job>>>);

impl Search {
    pub(super) fn cancel(&self) {
        if let Some(job) = self.0.borrow_mut().take() {
            job.active.store(false, Ordering::Release);
        }
    }

    fn begin(&self, media: Media) -> Option<Job> {
        if self
            .0
            .borrow()
            .as_ref()
            .is_some_and(|job| job.media == media && job.active.load(Ordering::Acquire))
        {
            return None;
        }
        self.cancel();
        let job = Job {
            media,
            active: Arc::new(AtomicBool::new(true)),
        };
        *self.0.borrow_mut() = Some(job.clone());
        Some(job)
    }

    pub(super) fn start(
        &self,
        app: &PlayerWindow,
        media: Media,
        path: PathBuf,
        playback: &PlaybackStore,
        sender: &CommandSender,
    ) {
        let Some(job) = self.begin(media) else {
            return;
        };
        announce(app, "Searching Shooter.cn…");
        let owner = Player {
            app: app.as_weak(),
            playback: playback.clone(),
        };
        let sender = sender.clone();
        let started = crate::background::spawn_named("riina-shooter-subtitles", move || {
            let current = || {
                job.active.load(Ordering::Acquire) && job.media.is_observed(&lock(&owner.playback))
            };
            let Some(result) = download_matches(&path, current) else {
                job.active.store(false, Ordering::Release);
                return;
            };
            let active = job.active.clone();
            let posted = crate::background::to_ui(owner.app.clone(), move |app| {
                job.finish(&app, &owner.playback, &sender, result);
            });
            if posted.is_err() {
                active.store(false, Ordering::Release);
            }
        });
        if let Err(error) = started {
            self.cancel();
            report(app, format!("Could not start Shooter.cn search: {error}"));
        }
    }
}

#[derive(Clone)]
struct Job {
    media: Media,
    active: Arc<AtomicBool>,
}

impl Job {
    fn finish(
        self,
        app: &PlayerWindow,
        playback: &PlaybackStore,
        sender: &CommandSender,
        result: Result<Batch, String>,
    ) {
        if !self.active.swap(false, Ordering::AcqRel)
            || !self.media.is_current(app, &lock(playback))
        {
            return;
        }
        let batch = match result {
            Ok(batch) => batch,
            Err(error) => return report(app, error),
        };
        let count = batch.paths.len();
        if count != 0
            && let Err(error) = self.media.attach(sender, batch.paths)
        {
            return report(app, format!("Could not load Shooter.cn subtitles: {error}"));
        }
        let message = match (batch.total, batch.first_error) {
            (0, _) => "No matching subtitles found on Shooter.cn.".into(),
            (total, Some(error)) => {
                format!("Queued {count} of {total} Shooter.cn subtitles. {error}")
            }
            _ => format!(
                "Queued {count} Shooter.cn subtitle{}.",
                if count == 1 { "" } else { "s" }
            ),
        };
        report(app, message);
    }
}

struct Batch {
    paths: Vec<String>,
    total: usize,
    first_error: Option<String>,
}

fn download_matches(path: &Path, current: impl Fn() -> bool) -> Option<Result<Batch, String>> {
    if !current() {
        return None;
    }
    let matches = match shooter_subtitles::search(path) {
        Ok(matches) => matches,
        Err(error) => return current().then_some(Err(error.to_string())),
    };
    let mut batch = Batch {
        paths: Vec::with_capacity(matches.len()),
        total: matches.len(),
        first_error: None,
    };
    for matched in matches {
        if !current() {
            return None;
        }
        let bytes = matched.download();
        if !current() {
            return None;
        }
        let path = bytes
            .and_then(|bytes| save_download(&matched.file_name(), &bytes))
            .map_err(String::from)
            .and_then(|path| {
                path.into_os_string()
                    .into_string()
                    .map_err(|_| "The subtitle cache path contains invalid Unicode".into())
            });
        match path {
            Ok(path) => batch.paths.push(path),
            Err(error) => {
                batch.first_error.get_or_insert(error);
            }
        }
    }
    current().then_some(Ok(batch))
}

fn announce(app: &PlayerWindow, message: impl Into<slint::SharedString>) {
    crate::video_osd::present(
        app,
        message,
        "",
        None,
        crate::video_osd::Visibility::Normal,
        crate::video_osd::CaptionLayout::Ellipsis,
    );
}

fn report(app: &PlayerWindow, message: String) {
    announce(app, message.as_str());
    crate::diagnostics::notice(app, message);
}

#[cfg(test)]
mod tests;
