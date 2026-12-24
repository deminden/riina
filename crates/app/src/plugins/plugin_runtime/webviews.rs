//! Overlay and sidebar API registration; effects cross to the UI as typed data.
use super::js_errors::JsContext;
use super::{
    AvailablePermissions, HostEvent,
    output::{record_overlay, record_plugin_sidebar},
};
use riina_core::{
    plugin::{OverlayIntent, OverlayState},
    plugin_sidebar::{PluginSidebarIntent, PluginSidebarState},
};
use rquickjs::{Ctx, Function, Object, function::Func};
use std::sync::{Arc, Mutex};

pub(super) fn install(
    ctx: Ctx<'_>,
    events: Arc<Mutex<Vec<HostEvent>>>,
    permissions: AvailablePermissions,
    overlay_state: Arc<Mutex<OverlayState>>,
    sidebar_state: Arc<Mutex<PluginSidebarState>>,
) -> rquickjs::Result<()> {
    install_overlay(
        ctx.clone(),
        &events,
        permissions.video_overlay,
        &overlay_state,
    )?;
    install_sidebar(ctx, events, sidebar_state)
}

/// Records overlay intents, each checked against the overlay permission.
#[derive(Clone)]
struct OverlayCalls {
    events: Arc<Mutex<Vec<HostEvent>>>,
    state: Arc<Mutex<OverlayState>>,
    permitted: bool,
}

impl OverlayCalls {
    /// Calls that change what the overlay shows do nothing without permission.
    fn record(&self, intent: OverlayIntent) -> rquickjs::Result<()> {
        if !self.permitted {
            return Ok(());
        }
        record_overlay(&self.events, &self.state, intent)
            .map_err(|error| JsContext::Overlay.error(error))?;
        Ok(())
    }

    /// Calls that open the overlay throw without permission.
    fn require(&self, intent: OverlayIntent) -> rquickjs::Result<()> {
        if !self.permitted {
            return Err(JsContext::OverlayPermission.error("overlay API called without permission"));
        }
        self.record(intent)
    }
}

/// Add the shared message calls and publish the API as `iina.<name>`.
fn publish<'js>(
    ctx: &Ctx<'js>,
    name: &str,
    api: Object<'js>,
    document_calls: Vec<&str>,
) -> rquickjs::Result<()> {
    let add_messages: Function = ctx.eval(include_str!("webview_messages.js"))?;
    add_messages.call::<_, ()>((api.clone(), document_calls))?;
    ctx.globals().get::<_, Object>("iina")?.set(name, api)
}

fn message_data(data: &str) -> rquickjs::Result<serde_json::Value> {
    serde_json::from_str(data).map_err(|error| JsContext::Json.error(error.to_string()))
}

fn install_overlay(
    ctx: Ctx<'_>,
    events: &Arc<Mutex<Vec<HostEvent>>>,
    can_use_overlay: bool,
    overlay_state: &Arc<Mutex<OverlayState>>,
) -> rquickjs::Result<()> {
    let overlay = Object::new(ctx.clone())?;
    let calls = OverlayCalls {
        events: events.clone(),
        state: overlay_state.clone(),
        permitted: can_use_overlay,
    };
    let call = calls.clone();
    overlay.set(
        "loadFile",
        Func::from(move |path: String| call.require(OverlayIntent::LoadFile(path.into()))),
    )?;
    let call = calls.clone();
    overlay.set(
        "simpleMode",
        Func::from(move || call.require(OverlayIntent::SimpleMode)),
    )?;
    for (method, intent) in [("show", OverlayIntent::Show), ("hide", OverlayIntent::Hide)] {
        let call = calls.clone();
        overlay.set(method, Func::from(move || call.record(intent.clone())))?;
    }
    let call = calls.clone();
    overlay.set(
        "setOpacity",
        Func::from(move |opacity: f64| call.record(OverlayIntent::SetOpacity(opacity))),
    )?;
    type TextIntent = fn(String) -> OverlayIntent;
    let text_intents: [(&str, TextIntent); 3] = [
        ("setStyle", OverlayIntent::SetStyle),
        ("setContent", OverlayIntent::SetContent),
        ("onMessage", OverlayIntent::OnMessage),
    ];
    for (method, intent) in text_intents {
        let call = calls.clone();
        overlay.set(
            method,
            Func::from(move |value: String| call.record(intent(value))),
        )?;
    }
    let call = calls.clone();
    overlay.set(
        "setClickable",
        Func::from(move |clickable: bool| call.record(OverlayIntent::SetClickable(clickable))),
    )?;
    overlay.set(
        "postMessage",
        Func::from(move |name: String, data: String| {
            if !calls.permitted {
                return Ok(());
            }
            let data = message_data(&data)?;
            calls.record(OverlayIntent::PostMessage { name, data })
        }),
    )?;
    publish(&ctx, "overlay", overlay, vec!["loadFile", "simpleMode"])
}

fn install_sidebar(
    ctx: Ctx<'_>,
    events: Arc<Mutex<Vec<HostEvent>>>,
    sidebar_state: Arc<Mutex<PluginSidebarState>>,
) -> rquickjs::Result<()> {
    let sidebar = Object::new(ctx.clone())?;
    let record = move |intent| -> rquickjs::Result<()> {
        record_plugin_sidebar(&events, &sidebar_state, intent)
            .map_err(|error| JsContext::Sidebar.error(error))?;
        Ok(())
    };
    for (method, intent) in [
        ("show", PluginSidebarIntent::Show),
        ("hide", PluginSidebarIntent::Hide),
    ] {
        let record = record.clone();
        sidebar.set(method, Func::from(move || record(intent.clone())))?;
    }
    let load = record.clone();
    sidebar.set(
        "loadFile",
        Func::from(move |path: String| load(PluginSidebarIntent::LoadFile(path.into()))),
    )?;
    let post = record.clone();
    sidebar.set(
        "postMessage",
        Func::from(move |name: String, data: String| {
            let data = message_data(&data)?;
            post(PluginSidebarIntent::PostMessage { name, data })
        }),
    )?;
    sidebar.set(
        "onMessage",
        Func::from(move |name: String| record(PluginSidebarIntent::OnMessage(name))),
    )?;
    publish(&ctx, "sidebar", sidebar, vec!["loadFile"])
}
