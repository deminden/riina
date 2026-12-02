//! Export playlist references using the compositor's active pointer grab.
mod pipe;

use super::{OpenDrop, activation, payload, protocol};
use crate::{PlayerWindow, platform::clipboard::uri_list};
use slint::{ComponentHandle, LogicalPosition};
use std::{cell::RefCell, collections::HashMap, sync::Arc};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    backend::ObjectId,
    protocol::{
        wl_data_device::WlDataDevice,
        wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_data_source::{self, WlDataSource},
        wl_surface::WlSurface,
    },
};

type ReturnDrop = Box<dyn FnOnce(LogicalPosition) -> Option<OpenDrop>>;

pub(super) struct Request {
    origin: slint::Weak<PlayerWindow>,
    uri_list: Arc<[u8]>,
    start: Box<dyn FnOnce(&PlayerWindow) -> bool>,
    return_drop: ReturnDrop,
}

thread_local! {
    static REQUEST: RefCell<Option<Request>> = const { RefCell::new(None) };
}

pub(crate) fn request(
    origin: &PlayerWindow,
    paths: &[String],
    start: impl FnOnce(&PlayerWindow) -> bool + 'static,
    return_drop: impl FnOnce(LogicalPosition) -> Option<OpenDrop> + 'static,
) {
    let Some(uri_list) = uri_list::encode(paths)
        .filter(|encoded| !encoded.is_empty() && encoded.len() <= payload::MAX_PAYLOAD)
    else {
        return;
    };
    REQUEST.replace(Some(Request {
        origin: origin.as_weak(),
        uri_list: uri_list.into_bytes().into(),
        start: Box::new(start),
        return_drop: Box::new(return_drop),
    }));
}

pub(super) fn take_request() -> Option<Request> {
    REQUEST.take()
}

impl Request {
    pub(super) fn submit(
        self,
        connection: &Connection,
        activation: &mut activation::State,
        submit: impl FnOnce(&ObjectId, &WlSurface, u32, Self),
    ) {
        let Some(app) = self
            .origin
            .upgrade()
            .filter(|app| app.window().is_visible())
        else {
            return;
        };
        activation::with_surface(app.window(), connection, |surface| {
            if let Some((seat, serial)) = activation.take_drag_serial(surface.id().protocol_id()) {
                submit(&seat, surface, serial, self);
            }
        });
    }
}

#[derive(Default)]
pub(super) struct Sources(HashMap<ObjectId, Source>);

struct Source {
    proxy: WlDataSource,
    device: ObjectId,
    surface: ObjectId,
    marker: String,
    origin: slint::Weak<PlayerWindow>,
    uri_list: Arc<[u8]>,
    return_drop: Option<ReturnDrop>,
    released: bool,
}

impl Sources {
    pub(super) fn start(
        &mut self,
        manager: &WlDataDeviceManager,
        device: &WlDataDevice,
        surface: &WlSurface,
        serial: u32,
        request: Request,
        queue: &QueueHandle<protocol::State>,
    ) {
        let Some(app) = request.origin.upgrade() else {
            return;
        };
        if !(request.start)(&app) {
            return;
        }
        let device_id = device.id();
        // A fresh pointer grab supersedes an unaccepted start. A released drag
        // may still be supplying bytes to a destination on the same seat.
        self.0
            .retain(|_, old| old.device != device_id || old.released);
        let source = manager.create_data_source(queue, ());
        let marker = format!("application/x-riina-playlist-{}", uuid::Uuid::new_v4());
        source.offer(payload::URI_LIST.to_owned());
        source.offer(marker.clone());
        source.set_actions(DndAction::Copy);
        device.start_drag(Some(&source), surface, None, serial);
        self.0.insert(
            source.id(),
            Source {
                proxy: source,
                device: device_id,
                surface: surface.id(),
                marker,
                origin: request.origin,
                uri_list: request.uri_list,
                return_drop: Some(request.return_drop),
                released: false,
            },
        );
    }

    pub(super) fn reap_closed_players(&mut self) {
        self.0.retain(|_, source| {
            source.released
                || source
                    .origin
                    .upgrade()
                    .is_some_and(|app| app.window().is_visible())
        });
    }

    pub(super) fn remove_device(&mut self, device: &ObjectId) {
        self.0.retain(|_, source| &source.device != device);
    }

    pub(super) fn return_source(
        &self,
        device: &ObjectId,
        surface: &ObjectId,
        mimes: &[String],
    ) -> Option<ObjectId> {
        self.0
            .iter()
            .find(|(_, source)| {
                &source.device == device
                    && &source.surface == surface
                    && mimes.contains(&source.marker)
            })
            .map(|(id, _)| id.clone())
    }

    pub(super) fn capture_return(
        &mut self,
        id: &ObjectId,
        at: LogicalPosition,
    ) -> Option<OpenDrop> {
        self.0.get_mut(id)?.return_drop.take()?(at)
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        self.proxy.destroy();
    }
}

impl Dispatch<WlDataSource, ()> for protocol::State {
    fn event(
        state: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = source.id();
        match event {
            wl_data_source::Event::Send { mime_type, fd } if mime_type == payload::URI_LIST => {
                if let Some(transfer) = state.sources.0.get(&id) {
                    pipe::send(fd, transfer.uri_list.clone());
                }
            }
            wl_data_source::Event::DndDropPerformed => {
                if let Some(transfer) = state.sources.0.get_mut(&id) {
                    transfer.released = true;
                }
            }
            wl_data_source::Event::Cancelled | wl_data_source::Event::DndFinished => {
                state.sources.0.remove(&id);
            }
            _ => {}
        }
    }
}
