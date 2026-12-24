//! File API bindings; PluginFiles owns path and permission validation.
use super::js_errors::JsContext;
use crate::plugin_files::{PluginFileHandle, PluginFiles};
use rquickjs::{Ctx, Object, function::Func};
use std::{
    collections::BTreeMap,
    fmt::Display,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering},
    },
};
const MAX_OPEN_FILE_HANDLES: usize = 64;

pub(super) fn install_plugin_file_api<'js>(
    ctx: Ctx<'js>,
    globals: Object<'js>,
    file_system: PluginFiles,
    file_system_granted: bool,
) -> rquickjs::Result<()> {
    let native = Object::new(ctx.clone())?;
    install_handles(&native, &file_system, file_system_granted)?;
    install_path_operations(&native, file_system, file_system_granted)?;
    globals.set("__riinaFile", native)?;
    ctx.eval::<(), _>(include_str!("file_api.js"))?;
    Ok(())
}

/// Turn a refused file operation into the exception a plugin sees.
fn refused(error: impl Display) -> rquickjs::Error {
    JsContext::PluginFile.error(error)
}

/// The files a plugin has open, by the number its script holds.
#[derive(Clone, Default)]
struct OpenFiles {
    handles: Arc<Mutex<BTreeMap<u32, PluginFileHandle>>>,
    last_id: Arc<AtomicU32>,
}

impl OpenFiles {
    fn table(&self) -> rquickjs::Result<MutexGuard<'_, BTreeMap<u32, PluginFileHandle>>> {
        self.handles
            .lock()
            .map_err(|_| refused("File handle table is unavailable"))
    }

    fn insert(&self, handle: PluginFileHandle) -> rquickjs::Result<u32> {
        let id = self.last_id.fetch_add(1, Ordering::Relaxed) + 1;
        let mut handles = self.table()?;
        if handles.len() >= MAX_OPEN_FILE_HANDLES {
            return Err(refused("Plugin file handle limit reached"));
        }
        handles.insert(id, handle);
        Ok(id)
    }

    fn with<T, E: Display>(
        &self,
        id: u32,
        action: impl FnOnce(&mut PluginFileHandle) -> Result<T, E>,
    ) -> rquickjs::Result<T> {
        let mut handles = self.table()?;
        let handle = handles.get_mut(&id).ok_or_else(closed)?;
        action(handle).map_err(refused)
    }

    fn close(&self, id: u32) -> rquickjs::Result<()> {
        self.table()?.remove(&id).map(drop).ok_or_else(closed)
    }
}

fn closed() -> rquickjs::Error {
    refused("File handle is closed")
}

fn encode_bytes(bytes: &[u8]) -> rquickjs::Result<String> {
    serde_json::to_string(bytes).map_err(refused)
}

fn install_handles(
    native: &Object<'_>,
    file_system: &PluginFiles,
    file_system_granted: bool,
) -> rquickjs::Result<()> {
    let open_files = OpenFiles::default();
    let files = file_system.clone();
    let open = open_files.clone();
    native.set(
        "__open",
        Func::from(move |path: String, mode: String| {
            let handle = files
                .open_handle(&path, &mode, file_system_granted)
                .map_err(refused)?;
            open.insert(handle)
        }),
    )?;
    let open = open_files.clone();
    native.set(
        "__offset",
        Func::from(move |id: u32| open.with(id, PluginFileHandle::offset)),
    )?;
    let open = open_files.clone();
    native.set(
        "__seek",
        Func::from(move |id: u32, offset: u64| open.with(id, |file| file.seek_to(offset))),
    )?;
    let open = open_files.clone();
    native.set(
        "__seekEnd",
        Func::from(move |id: u32| open.with(id, PluginFileHandle::seek_to_end)),
    )?;
    let open = open_files.clone();
    native.set(
        "__readHandle",
        Func::from(move |id: u32, length: i64| {
            let length =
                usize::try_from(length).map_err(|_| refused("Read length must be non-negative"))?;
            encode_bytes(&open.with(id, |file| file.read(length))?)
        }),
    )?;
    let open = open_files.clone();
    native.set(
        "__readHandleEnd",
        Func::from(move |id: u32| encode_bytes(&open.with(id, PluginFileHandle::read_to_end)?)),
    )?;
    let open = open_files.clone();
    native.set(
        "__writeHandle",
        Func::from(move |id: u32, encoded_bytes: String| {
            let bytes: Vec<u8> = serde_json::from_str(&encoded_bytes).map_err(refused)?;
            open.with(id, |file| file.write(&bytes))
        }),
    )?;
    let open = open_files.clone();
    native.set(
        "__writeHandleText",
        Func::from(move |id: u32, content: String| {
            open.with(id, |file| file.write(content.as_bytes()))
        }),
    )?;
    native.set("__close", Func::from(move |id: u32| open_files.close(id)))?;
    Ok(())
}

fn install_path_operations(
    native: &Object<'_>,
    file_system: PluginFiles,
    file_system_granted: bool,
) -> rquickjs::Result<()> {
    let files = file_system.clone();
    native.set(
        "__exists",
        Func::from(move |path: String| -> rquickjs::Result<bool> {
            files.exists(&path, file_system_granted).map_err(refused)
        }),
    )?;
    let files = file_system.clone();
    native.set(
        "__showInFinder",
        Func::from(move |path: String| -> rquickjs::Result<()> {
            let path = files
                .existing_path(&path, file_system_granted)
                .map_err(refused)?;
            crate::platform::reveal_files(&[path])
                .map_err(|error| refused(format!("Could not reveal file: {error}")))
        }),
    )?;
    let files = file_system.clone();
    native.set(
        "__read",
        Func::from(
            move |path: String, options: String| -> rquickjs::Result<String> {
                files
                    .read_text(&path, &options, file_system_granted)
                    .map_err(refused)
            },
        ),
    )?;
    let files = file_system.clone();
    native.set(
        "__write",
        Func::from(
            move |path: String, content: String| -> rquickjs::Result<()> {
                files
                    .write_text(&path, &content, file_system_granted)
                    .map_err(refused)
            },
        ),
    )?;
    let files = file_system.clone();
    native.set(
        "__delete",
        Func::from(move |path: String| -> rquickjs::Result<()> {
            files.delete(&path).map_err(refused)
        }),
    )?;
    let files = file_system.clone();
    native.set(
        "__trash",
        Func::from(move |path: String| -> rquickjs::Result<()> {
            files.trash(&path, file_system_granted).map_err(refused)
        }),
    )?;
    let files = file_system.clone();
    native.set(
        "__move",
        Func::from(
            move |source: String, destination: String| -> rquickjs::Result<()> {
                files
                    .move_path(&source, &destination, file_system_granted)
                    .map_err(refused)
            },
        ),
    )?;
    native.set(
        "__list",
        Func::from(
            move |path: String, options: String| -> rquickjs::Result<String> {
                file_system
                    .list(&path, &options, file_system_granted)
                    .map_err(refused)
            },
        ),
    )?;
    Ok(())
}
