//! Keep user playlist edits in submission order while additions are prepared.
use super::player_ui::ObserverId;
use crate::{PlayerWindow, background, diagnostics, file_selection};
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
    Add(Command),
    Change(Command),
}

impl Edit {
    fn send(self, sender: &CommandSender) -> Result<(), String> {
        match self {
            Self::Add(command) => sender.send_playlist_edit(command),
            Self::Change(command) => sender.send(command),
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
}

impl Queue {
    pub(super) fn has_pending_media(&self) -> bool {
        self.replacing_media || !self.slots.is_empty()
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

    fn complete(&mut self, id: u64, edit: Prepared) -> Vec<Prepared> {
        let Some(slot) = self.slots.iter_mut().find(|slot| slot.id == id) else {
            return Vec::new();
        };
        slot.edit = Some(edit);
        self.take_ready()
    }

    fn take_ready(&mut self) -> Vec<Prepared> {
        let mut ready = Vec::new();
        if !self.replacing_media {
            while let Some(edit) = self.slots.front_mut().and_then(|slot| slot.edit.take()) {
                self.slots.pop_front();
                ready.push(edit);
            }
        }
        ready
    }

    fn retire(&mut self) -> VecDeque<Slot> {
        self.retired.store(true, Ordering::Relaxed);
        self.retired = Arc::default();
        std::mem::take(&mut self.slots)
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

pub(super) fn retire_media(app: &PlayerWindow) {
    if let Some(queue) = queue(app) {
        let mut queue = queue.borrow_mut();
        drop(queue.retire());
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
        let ready = {
            let mut queue = queue.borrow_mut();
            queue.replacing_media = false;
            queue.take_ready()
        };
        publish(app, sender, ready);
    }
}

pub(super) fn clear(app: &PlayerWindow, sender: &CommandSender) -> Result<(), String> {
    if let Some(queue) = queue(app) {
        // Clear cancels additions that have not yet reached mpv. Earlier edits
        // can still affect the current item that native Clear would retain.
        let pending = queue.borrow_mut().retire();
        let changes = pending
            .into_iter()
            .filter_map(|slot| slot.edit)
            .filter(|edit| matches!(edit, Ok(Edit::Change(_))));
        publish(app, sender, changes);
    }
    sender
        .send_playlist_edit(Command::ClearPlaylist)
        .map_err(String::from)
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

fn submit(app: &PlayerWindow, sender: &CommandSender, edit: Edit) -> Result<(), String> {
    if let Some(queue) = queue(app) {
        let mut queue = queue.borrow_mut();
        if queue.replacing_media || !queue.slots.is_empty() {
            queue.reserve(Some(Ok(edit)))?;
            return Ok(());
        }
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
            let ready = queue.borrow_mut().complete(id, result);
            publish(&app, &commands, ready);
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
        let ready = queue.borrow_mut().complete(id, Err(error.to_string()));
        publish(app, sender, ready);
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

fn publish(app: &PlayerWindow, sender: &CommandSender, ready: impl IntoIterator<Item = Prepared>) {
    for result in ready {
        if let Err(error) = result.and_then(|edit| edit.send(sender)) {
            diagnostics::report(app, error);
        }
    }
}

#[cfg(test)]
pub(in crate::player) mod tests;
