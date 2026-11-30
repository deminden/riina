//! Keep playlist changes and navigation ordered across folder scans and frame captures.
use super::player_ui::{NavigationCapture, ObserverId};
use crate::{PlayerWindow, background, diagnostics, file_selection};
use riina_core::Command;
use riina_mpv::CommandSender;
use riina_ui::PlayerCropState;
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
    Add(Command),
    Change(Command),
    Navigate(Command),
    Clear,
}

impl Edit {
    fn send(self, sender: &CommandSender) -> Result<(), String> {
        match self {
            Self::Add(command) => sender.send_playlist_edit(command),
            Self::Change(command) | Self::Navigate(command) => sender.send(command),
            Self::Clear => sender.send_playlist_edit(Command::ClearPlaylist),
        }
        .map_err(String::from)
    }
}

type Prepared = Result<Edit, String>;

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

    fn reserve(&mut self, edit: Option<Prepared>) -> Result<u64, String> {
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

pub(super) fn clear(app: &PlayerWindow, sender: &CommandSender) -> Result<(), String> {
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
) -> Result<(), String> {
    submit(app, sender, Edit::Add(command))?;
    if let Some(observer) = ObserverId::for_window(app) {
        observer.supersede_media();
    }
    Ok(())
}

pub(super) fn submit_change(
    app: &PlayerWindow,
    sender: &CommandSender,
    command: Command,
) -> Result<(), String> {
    submit(app, sender, Edit::Change(command))
}

pub(super) fn navigate(
    app: &PlayerWindow,
    sender: &CommandSender,
    command: Command,
) -> Result<(), String> {
    if navigation_blocked(app, &command) {
        return Ok(());
    }
    submit(app, sender, Edit::Navigate(command))
}

fn navigation_blocked(app: &PlayerWindow, command: &Command) -> bool {
    matches!(command, Command::PlaylistNext | Command::PlaylistPrevious)
        && app.global::<PlayerCropState>().get_crop_editing()
}

fn submit(app: &PlayerWindow, sender: &CommandSender, edit: Edit) -> Result<(), String> {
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
) -> Result<(), String> {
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
) -> Result<(), String> {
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
        return Err(error.to_string());
    }
    if let Err(error) = background::spawn_named("riina-playlist-insertion", move || {
        let cancelled = || retired.load(Ordering::Relaxed);
        if !cancelled() {
            let value = references().and_then(|paths| prepare_command(paths, insertion, cancelled));
            let _ = ready.send(value);
        }
    }) {
        complete(app, sender, &queue, id, Err(error.to_string()));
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
    Ok(Edit::Add(match insertion {
        Insertion::Append => Command::AppendFiles(paths),
        Insertion::Before(before_id) => Command::InsertPlaylistFilesBefore { paths, before_id },
    }))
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
            (Ok(Edit::Navigate(command)), _) if navigation_blocked(app, &command) => {}
            (Ok(Edit::Navigate(command)), Some(capture)) => {
                queue.borrow_mut().capturing = true;
                let weak_queue = Rc::downgrade(queue);
                let weak_app = app.as_weak();
                let commands = sender.clone();
                capture.start(sender, move || {
                    if let (Some(app), Some(queue)) = (weak_app.upgrade(), weak_queue.upgrade()) {
                        finish_navigation(&app, &commands, &queue, command);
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
    first: Command,
) {
    let batch = {
        let mut queue = queue.borrow_mut();
        queue.capturing = false;
        // Adjacent keys can share one outgoing frame. An intervening edit
        // needs to reach the worker before the next capture starts.
        let mut batch = vec![first];
        while let Some(Slot {
            edit: Some(Ok(Edit::Navigate(command))),
            ..
        }) = queue
            .slots
            .pop_front_if(|slot| matches!(slot.edit, Some(Ok(Edit::Navigate(_)))))
        {
            batch.push(command);
        }
        batch
    };
    for command in batch {
        if !navigation_blocked(app, &command) {
            publish(app, sender, Ok(Edit::Navigate(command)));
        }
    }
    drain(app, sender, queue);
}

fn publish(app: &PlayerWindow, sender: &CommandSender, result: Prepared) {
    if let Err(error) = result.and_then(|edit| edit.send(sender)) {
        diagnostics::report(app, error);
    }
}

#[cfg(test)]
pub(in crate::player) mod tests;
