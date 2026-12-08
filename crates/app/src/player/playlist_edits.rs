//! Keep playlist changes and navigation ordered across folder scans and frame captures.
mod error;

use super::player_ui::{NavigationCapture, ObserverId};
use crate::{PlayerWindow, background, diagnostics, file_selection};
pub(crate) use error::PlaylistEditError;
use riina_core::Command;
use riina_mpv::CommandSender;
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone, Copy)]
pub(super) enum Insertion {
    Append,
    Before(Option<i64>),
}

#[derive(Debug, PartialEq)]
enum Edit {
    Add(Intent),
    Change(Intent),
    Navigate(Intent),
    Clear,
}

impl Edit {
    fn send(self, sender: &CommandSender) -> Result<(), PlaylistEditError> {
        match self {
            Self::Add(intent) => intent.send(sender, CommandSender::send_playlist_edit),
            Self::Change(intent) | Self::Navigate(intent) => {
                intent.send(sender, CommandSender::send)
            }
            Self::Clear => sender.send_playlist_edit(Command::ClearPlaylist),
        }
        .map_err(PlaylistEditError::Engine)
    }
}

#[derive(Debug, PartialEq)]
struct Intent {
    command: Command,
    generation: Option<u64>,
}

impl From<Command> for Intent {
    fn from(command: Command) -> Self {
        Self {
            command,
            generation: None,
        }
    }
}

impl Intent {
    fn send(
        self,
        sender: &CommandSender,
        unscoped: fn(&CommandSender, Command) -> Result<(), riina_mpv::EngineError>,
    ) -> Result<(), riina_mpv::EngineError> {
        match self.generation {
            Some(generation) => sender.send_for_media(generation, self.command),
            None => unscoped(sender, self.command),
        }
    }
}

type Prepared = Result<Edit, PlaylistEditError>;

struct Slot {
    id: u64,
    edit: Option<Prepared>,
}

#[derive(Default)]
pub(in crate::player) struct Queue {
    slots: VecDeque<Slot>,
    next: u64,
    retired: Arc<AtomicBool>,
    replacing_media: bool,
    capture: Option<NavigationCapture>,
    capturing: bool,
}

impl Queue {
    pub(super) fn has_pending_media(&self) -> bool {
        self.replacing_media || self.capturing || !self.slots.is_empty()
    }

    fn reserve(&mut self, edit: Option<Prepared>) -> Result<u64, PlaylistEditError> {
        if self.slots.len() >= 32 {
            return Err("Too many playlist edits are pending".into());
        }
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        self.slots.push_back(Slot { id, edit });
        Ok(id)
    }

    fn complete(&mut self, id: u64, edit: Prepared) -> bool {
        let Some(slot) = self.slots.iter_mut().find(|slot| slot.id == id) else {
            return false;
        };
        slot.edit = Some(edit);
        true
    }

    fn take_ready(&mut self) -> Option<Prepared> {
        if self.replacing_media || self.capturing {
            return None;
        }
        self.slots.pop_front_if(|slot| slot.edit.is_some())?.edit
    }

    fn cancel_preparation(&mut self) {
        std::mem::take(&mut self.retired).store(true, Ordering::Relaxed);
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        self.retired.store(true, Ordering::Relaxed);
    }
}

fn queue(app: &PlayerWindow) -> Option<Rc<RefCell<Queue>>> {
    ObserverId::for_window(app)?.playlist_edits()
}

pub(super) fn install_capture(app: &PlayerWindow, capture: NavigationCapture) {
    if let Some(queue) = queue(app) {
        queue.borrow_mut().capture = Some(capture);
    }
}

pub(super) fn retire_media(app: &PlayerWindow) {
    if let Some(queue) = queue(app) {
        let mut queue = queue.borrow_mut();
        queue.cancel_preparation();
        queue.slots.clear();
        if let Some(capture) = &queue.capture {
            capture.cancel();
        }
        queue.capturing = false;
        queue.replacing_media = false;
    }
}

pub(super) fn hold_for_open(app: &PlayerWindow) {
    if let Some(queue) = queue(app) {
        queue.borrow_mut().replacing_media = true;
    }
}

pub(super) fn release_after_open(app: &PlayerWindow, sender: &CommandSender) {
    if let Some(queue) = queue(app) {
        queue.borrow_mut().replacing_media = false;
        drain(app, sender, &queue);
    }
}

pub(super) fn clear(app: &PlayerWindow, sender: &CommandSender) -> Result<(), PlaylistEditError> {
    if let Some(queue) = queue(app) {
        // Clear cancels additions that have not yet reached mpv. Earlier edits
        // can still affect the current item that native Clear would retain.
        let mut queue = queue.borrow_mut();
        queue.cancel_preparation();
        queue.slots.retain(|slot| {
            matches!(
                slot.edit,
                Some(Ok(Edit::Change(_) | Edit::Navigate(_) | Edit::Clear))
            )
        });
    }
    submit(app, sender, Edit::Clear)
}

pub(super) fn submit_addition(
    app: &PlayerWindow,
    sender: &CommandSender,
    command: Command,
) -> Result<(), PlaylistEditError> {
    submit(app, sender, Edit::Add(command.into()))?;
    if let Some(observer) = ObserverId::for_window(app) {
        observer.supersede_media();
    }
    Ok(())
}

pub(super) fn submit_change(
    app: &PlayerWindow,
    sender: &CommandSender,
    command: Command,
) -> Result<(), PlaylistEditError> {
    submit(app, sender, Edit::Change(command.into()))
}

pub(super) fn navigate(
    app: &PlayerWindow,
    sender: &CommandSender,
    command: Command,
) -> Result<(), PlaylistEditError> {
    submit(app, sender, Edit::Navigate(command.into()))
}

/// Queue a desktop request without letting it apply to a replacement file.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows", test))]
pub(crate) fn submit_for_media(
    app: &PlayerWindow,
    sender: &CommandSender,
    generation: u64,
    command: Command,
) -> Result<(), PlaylistEditError> {
    if queue(app).is_some_and(|queue| queue.borrow().replacing_media) {
        return Ok(());
    }
    let intent = Intent {
        command,
        generation: Some(generation),
    };
    let edit = match intent.command {
        Command::InsertPlaylistTrack { .. } => Edit::Add(intent),
        Command::StepPlaylistPreservingPause(_) | Command::SelectPlaylistId(_) => {
            Edit::Navigate(intent)
        }
        Command::RemovePlaylistId(_) | Command::SetPlaylistShuffle(_) => Edit::Change(intent),
        _ => return Err("Expected a desktop playlist command".into()),
    };
    submit(app, sender, edit)
}

fn navigation_blocked(app: &PlayerWindow, command: &Command) -> bool {
    matches!(
        command,
        Command::PlaylistNext | Command::PlaylistPrevious | Command::StepPlaylistPreservingPause(_)
    ) && app.crop_state().get_crop_editing()
}

fn submit(app: &PlayerWindow, sender: &CommandSender, edit: Edit) -> Result<(), PlaylistEditError> {
    if matches!(&edit, Edit::Navigate(intent) if navigation_blocked(app, &intent.command)) {
        return Ok(());
    }
    if let Some(queue) = queue(app)
        && {
            let queue = queue.borrow();
            queue.has_pending_media()
                || matches!(edit, Edit::Navigate(_)) && queue.capture.is_some()
        }
    {
        queue.borrow_mut().reserve(Some(Ok(edit)))?;
        drain(app, sender, &queue);
        return Ok(());
    }
    edit.send(sender)
}

pub(crate) fn add_files(
    app: &PlayerWindow,
    sender: &CommandSender,
    paths: Vec<String>,
) -> Result<(), PlaylistEditError> {
    if paths.is_empty() {
        return Ok(());
    }
    prepare(app, sender, Insertion::Append, move || Ok(paths))
}

pub(super) fn prepare(
    app: &PlayerWindow,
    sender: &CommandSender,
    insertion: Insertion,
    references: impl FnOnce() -> Result<Vec<String>, String> + Send + 'static,
) -> Result<(), PlaylistEditError> {
    let observer = ObserverId::for_window(app).ok_or("The player is closed")?;
    let queue = observer.playlist_edits().ok_or("The player is closed")?;
    let (id, retired) = {
        let mut queue = queue.borrow_mut();
        (queue.reserve(None)?, queue.retired.clone())
    };
    observer.supersede_media();
    let window = app.as_weak();
    let (ready, result) = tokio::sync::oneshot::channel();
    let commands = sender.clone();
    let weak_queue = Rc::downgrade(&queue);
    if let Err(error) = slint::spawn_local(async move {
        let result = result
            .await
            .unwrap_or_else(|_| Err("Could not prepare playlist files".into()));
        if let (Some(app), Some(queue)) = (window.upgrade(), weak_queue.upgrade()) {
            complete(&app, &commands, &queue, id, result);
        }
    }) {
        queue.borrow_mut().slots.pop_back();
        return Err(PlaylistEditError::EventLoop(error));
    }
    if let Err(error) = background::spawn_named("riina-playlist-insertion", move || {
        let cancelled = || retired.load(Ordering::Relaxed);
        if !cancelled() {
            let value = references()
                .map_err(PlaylistEditError::References)
                .and_then(|paths| prepare_command(paths, insertion, cancelled));
            // The requester may have stopped waiting; the reply then has no recipient.
            let _ = ready.send(value);
        }
    }) {
        complete(
            app,
            sender,
            &queue,
            id,
            Err(PlaylistEditError::Worker(error)),
        );
    }
    Ok(())
}

fn prepare_command(
    paths: Vec<String>,
    insertion: Insertion,
    cancelled: impl Fn() -> bool,
) -> Prepared {
    let paths = file_selection::prepare_cancellable(paths, false, cancelled)?;
    if paths.is_empty() {
        return Err("No playable files were found for the playlist".into());
    }
    let command = match insertion {
        Insertion::Append => Command::AppendFiles(paths),
        Insertion::Before(before_id) => Command::InsertPlaylistFilesBefore { paths, before_id },
    };
    Ok(Edit::Add(command.into()))
}

fn complete(
    app: &PlayerWindow,
    sender: &CommandSender,
    queue: &Rc<RefCell<Queue>>,
    id: u64,
    result: Prepared,
) {
    if queue.borrow_mut().complete(id, result) {
        drain(app, sender, queue);
    }
}

fn drain(app: &PlayerWindow, sender: &CommandSender, queue: &Rc<RefCell<Queue>>) {
    loop {
        let next = queue.borrow_mut().take_ready();
        let Some(next) = next else { return };
        let capture = queue.borrow().capture.clone();
        match (next, capture) {
            (Ok(Edit::Navigate(intent)), _) if navigation_blocked(app, &intent.command) => {}
            (Ok(Edit::Navigate(intent)), Some(capture)) => {
                queue.borrow_mut().capturing = true;
                let weak_queue = Rc::downgrade(queue);
                let weak_app = app.as_weak();
                let commands = sender.clone();
                capture.start(sender, move || {
                    if let (Some(app), Some(queue)) = (weak_app.upgrade(), weak_queue.upgrade()) {
                        finish_navigation(&app, &commands, &queue, intent);
                    }
                });
                return;
            }
            (edit, _) => publish(app, sender, edit),
        }
    }
}

fn finish_navigation(
    app: &PlayerWindow,
    sender: &CommandSender,
    queue: &Rc<RefCell<Queue>>,
    first: Intent,
) {
    let batch = {
        let mut queue = queue.borrow_mut();
        queue.capturing = false;
        // Adjacent keys can share one outgoing frame. An intervening edit
        // needs to reach the worker before the next capture starts.
        let mut batch = vec![first];
        while let Some(Slot {
            edit: Some(Ok(Edit::Navigate(intent))),
            ..
        }) = queue
            .slots
            .pop_front_if(|slot| matches!(slot.edit, Some(Ok(Edit::Navigate(_)))))
        {
            batch.push(intent);
        }
        batch
    };
    for intent in batch {
        if !navigation_blocked(app, &intent.command) {
            publish(app, sender, Ok(Edit::Navigate(intent)));
        }
    }
    drain(app, sender, queue);
}

fn publish(app: &PlayerWindow, sender: &CommandSender, result: Prepared) {
    if let Err(error) = result.and_then(|edit| edit.send(sender)) {
        diagnostics::report(app, error.to_string());
    }
}

#[cfg(test)]
pub(in crate::player) mod tests;
