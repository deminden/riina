//! Bridge between a plugin realm and its standalone window on the UI thread.
use super::js_errors::JsContext;
#[cfg(test)]
mod tests;

use super::{ExecutionControl, RuntimeCommand};
use riina_core::plugin_window::{
    Frame, Intent, Presentation, Properties, State, WindowError, validate_message,
};
use rquickjs::{Context, Function, Object, Value, function::Func};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
        mpsc::SyncSender,
    },
};

#[derive(Clone, Default)]
pub(crate) struct Hub {
    registry: Arc<Mutex<Registry>>,
    revision: Option<Arc<AtomicU64>>,
}

#[derive(Default)]
struct Registry {
    next_id: u64,
    entries: Vec<Weak<Endpoint>>,
}

impl Hub {
    pub(crate) fn new(track_changes: bool) -> Self {
        Self {
            registry: Arc::default(),
            revision: track_changes.then(Arc::default),
        }
    }

    pub(super) fn register(
        &self,
        name: String,
        root: Option<PathBuf>,
        execution: Arc<ExecutionControl>,
        commands: SyncSender<RuntimeCommand>,
    ) -> Arc<Endpoint> {
        let mut registry = riina_core::sync::lock(&self.registry);
        let id = registry.next_id;
        registry.next_id = registry.next_id.wrapping_add(1);
        let endpoint = Arc::new(Endpoint {
            id,
            origin: uuid::Uuid::new_v4(),
            name,
            root,
            execution,
            commands,
            state: Mutex::default(),
            document: AtomicU64::default(),
            revision: self.revision.clone(),
        });
        registry.entries.push(Arc::downgrade(&endpoint));
        endpoint
    }

    pub(crate) fn live_entries(&self) -> Vec<Arc<Endpoint>> {
        let mut registry = riina_core::sync::lock(&self.registry);
        let mut open = Vec::new();
        registry.entries.retain(|weak| {
            let Some(endpoint) = weak.upgrade().filter(|endpoint| endpoint.is_live()) else {
                return false;
            };
            open.push(endpoint);
            true
        });
        open
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
            .as_ref()
            .map_or(0, |revision| revision.load(Ordering::Acquire))
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn has_open_window(&self) -> bool {
        self.live_entries().iter().any(|endpoint| {
            endpoint
                .state
                .try_lock()
                .map_or(true, |state| state.presentation().visible)
        })
    }
}

pub(crate) struct Endpoint {
    pub(crate) id: u64,
    pub(crate) origin: uuid::Uuid,
    pub(crate) name: String,
    root: Option<PathBuf>,
    execution: Arc<ExecutionControl>,
    commands: SyncSender<RuntimeCommand>,
    state: Mutex<State>,
    document: AtomicU64,
    revision: Option<Arc<AtomicU64>>,
}

#[derive(Debug)]
enum EndpointError {
    Stopped,
    Unavailable,
    Request(WindowError),
}

impl std::fmt::Display for EndpointError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stopped => out.write_str("The standalone window's plugin has stopped"),
            Self::Unavailable => out.write_str("Standalone window state is unavailable"),
            Self::Request(error) => std::fmt::Display::fmt(error, out),
        }
    }
}

impl Endpoint {
    pub(crate) fn package_root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub(crate) fn snapshot(&self, seen: Option<u64>) -> Option<Presentation> {
        let state = self.state.try_lock().ok()?;
        let presentation = state.presentation();
        (seen != Some(presentation.revision)).then(|| presentation.clone())
    }

    pub(crate) fn take_messages(&self, document: u64) -> Vec<(String, serde_json::Value)> {
        self.state
            .try_lock()
            .map_or_else(|_| Vec::new(), |mut state| state.take_messages(document))
    }

    pub(crate) fn user_closed(&self) {
        // A stopped runtime has no window left to close.
        let _ = self.apply(Intent::Close);
    }

    pub(crate) fn presentation_failed(&self, revision: u64) {
        let mut state = riina_core::sync::lock(&self.state);
        if state.presentation().revision == revision {
            // Closing a window state cannot fail.
            let _ = state.apply(Intent::Close);
            drop(state);
            self.record_change();
        }
    }

    pub(crate) fn receive(&self, document: u64, name: String, data: serde_json::Value) {
        // Check the document again when the realm consumes a queued message.
        if self.is_live()
            && self.document.load(Ordering::Acquire) == document
            && validate_message(&name, &data).is_ok()
        {
            // A full or closed runtime queue drops the message.
            let _ = self
                .commands
                .try_send(RuntimeCommand::DeliverStandaloneMessage(
                    document, name, data,
                ));
        }
    }

    pub(super) fn dispatch(
        &self,
        context: &Context,
        document: u64,
        name: String,
        data: serde_json::Value,
    ) -> Result<(), super::PluginRuntimeError> {
        if riina_core::sync::lock(&self.state)
            .presentation()
            .document_id
            != document
        {
            return Ok(());
        }
        context
            .with(|ctx| {
                let callback: Function<'_> = ctx.globals().get("__riinaStandaloneMessage")?;
                let json = serde_json::to_string(&data)
                    .map_err(|error| JsContext::StandaloneWindow.error(error))?;
                let argument: Value<'_> = ctx.json_parse(json)?;
                callback
                    .call::<_, ()>((name, argument))
                    .inspect_err(|error| {
                        if error.is_exception() {
                            ctx.catch();
                        }
                    })
            })
            .map_err(super::PluginRuntimeError::from)
    }

    pub(crate) fn is_live(&self) -> bool {
        !self.execution.is_cancelled()
    }

    fn apply(&self, intent: Intent) -> Result<(), EndpointError> {
        if !self.is_live() {
            return Err(EndpointError::Stopped);
        }
        let mut state = self.state.lock().map_err(|_| EndpointError::Unavailable)?;
        state.apply(intent).map_err(EndpointError::Request)?;
        self.document
            .store(state.presentation().document_id, Ordering::Release);
        drop(state);
        self.record_change();
        Ok(())
    }

    fn record_change(&self) {
        if let Some(revision) = &self.revision {
            revision.fetch_add(1, Ordering::Release);
        }
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.record_change();
    }
}

pub(super) fn install<'js>(api: &Object<'js>, endpoint: &Arc<Endpoint>) -> rquickjs::Result<()> {
    let ctx = api.ctx();
    let native = Object::new(ctx.clone())?;
    for (method, intent) in [
        ("open", Intent::Open),
        ("close", Intent::Close),
        ("simpleMode", Intent::SimpleMode),
    ] {
        let endpoint = endpoint.clone();
        native.set(
            method,
            Func::from(move || {
                endpoint
                    .apply(intent.clone())
                    .map_err(|error| JsContext::StandaloneWindow.error(error))
            }),
        )?;
    }
    for (method, convert) in [
        ("loadFile", load_file as fn(String) -> Intent),
        ("setStyle", Intent::SetStyle),
        ("setContent", Intent::SetContent),
    ] {
        let endpoint = endpoint.clone();
        native.set(
            method,
            Func::from(move |value: String| {
                endpoint
                    .apply(convert(value))
                    .map_err(|error| JsContext::StandaloneWindow.error(error))
            }),
        )?;
    }
    let visibility = endpoint.clone();
    native.set(
        "isOpen",
        Func::from(move || {
            riina_core::sync::lock(&visibility.state)
                .presentation()
                .visible
        }),
    )?;
    let properties = endpoint.clone();
    native.set(
        "setProperty",
        Func::from(move |json: String| {
            let value: Properties = serde_json::from_str(&json)
                .map_err(|error| JsContext::StandaloneWindow.error(error))?;
            properties
                .apply(Intent::SetProperties(value))
                .map_err(|error| JsContext::StandaloneWindow.error(error))
        }),
    )?;
    let frame = endpoint.clone();
    native.set(
        "setFrame",
        Func::from(move |json: String| {
            let value: Frame = serde_json::from_str(&json)
                .map_err(|error| JsContext::StandaloneWindow.error(error))?;
            frame
                .apply(Intent::SetFrame(value))
                .map_err(|error| JsContext::StandaloneWindow.error(error))
        }),
    )?;
    let endpoint = endpoint.clone();
    native.set(
        "postMessage",
        Func::from(move |name: String, json: String| {
            let data = serde_json::from_str(&json)
                .map_err(|error| JsContext::StandaloneWindow.error(error))?;
            endpoint
                .apply(Intent::PostMessage(name, data))
                .map_err(|error| JsContext::StandaloneWindow.error(error))
        }),
    )?;
    let setup: Function<'_> = ctx.eval(include_str!("standalone.js"))?;
    let deliver: Function<'_> = setup.call((api.clone(), native))?;
    ctx.globals().set("__riinaStandaloneMessage", deliver)
}

fn load_file(value: String) -> Intent {
    Intent::LoadFile(value.into())
}
