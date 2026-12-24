//! Bounded network workers report results back to the owning runtime.
use super::js_errors::JsContext;
use super::{AvailablePermissions, RuntimeCommand};
use crate::{
    plugin_files::PluginFiles,
    plugin_http::{perform_http_download, perform_http_request, perform_xmlrpc_call},
};
use riina_core::plugin::network_url_allowed;
use rquickjs::{Ctx, Object, function::Func};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
    mpsc::SyncSender,
};
const MAX_ACTIVE_NETWORK_REQUESTS: usize = 8;
const MAX_NETWORK_REQUEST_BYTES: usize = 1024 * 1024;

#[derive(Clone)]
pub(super) struct NetworkWorkerContext {
    pub(super) commands: SyncSender<RuntimeCommand>,
    pub(super) allowed_domains: Vec<String>,
    pub(super) active: Arc<AtomicUsize>,
}

pub(super) fn install<'js>(
    ctx: Ctx<'js>,
    file_system: PluginFiles,
    permissions: AvailablePermissions,
    network: &NetworkWorkerContext,
) -> rquickjs::Result<()> {
    if !permissions.network_request {
        return Ok(());
    }
    let globals = ctx.globals();
    let http = Object::new(ctx.clone())?;
    register_http_requests(&http, network)?;
    register_http_downloads(&http, network, file_system, permissions.file_system)?;
    register_xmlrpc_calls(&http, network)?;
    globals.set("__riinaHttp", http)?;
    ctx.eval::<(), _>(include_str!("network_api.js"))?;
    Ok(())
}

impl NetworkWorkerContext {
    fn check_url(&self, url: &str) -> rquickjs::Result<()> {
        if network_url_allowed(url, &self.allowed_domains) {
            Ok(())
        } else {
            Err(JsContext::Http.error("Plugin is not allowed to access this URL"))
        }
    }

    /// Run `work` with the allowed domains on its own thread and deliver its
    /// result. `what` names the work in the exception for a thread that could
    /// not start.
    fn start(
        &self,
        thread: &str,
        what: &str,
        work: impl FnOnce(&[String]) -> RuntimeCommand + Send + 'static,
    ) -> rquickjs::Result<()> {
        let slot = NetworkRequestSlot::acquire(self.active.clone()).ok_or_else(|| {
            JsContext::Http.error("Plugin has reached the 8 active HTTP request limit")
        })?;
        let sender = self.commands.clone();
        let domains = self.allowed_domains.clone();
        crate::background::spawn_named(thread, move || slot.deliver(&sender, work(&domains)))
            .map_err(|error| JsContext::Http.error(format!("Could not start {what}: {error}")))?;
        Ok(())
    }
}

/// Parse the request options and check the URL and size they arrive with.
fn checked_options(
    network: &NetworkWorkerContext,
    url: &str,
    options: &str,
) -> rquickjs::Result<serde_json::Value> {
    let options: serde_json::Value =
        serde_json::from_str(options).map_err(|error| JsContext::Http.error(error.to_string()))?;
    network.check_url(url)?;
    if options.to_string().len() > MAX_NETWORK_REQUEST_BYTES {
        return Err(JsContext::Http.error("HTTP request options exceed the 1 MiB limit"));
    }
    Ok(options)
}

fn register_http_requests(
    http: &Object<'_>,
    network: &NetworkWorkerContext,
) -> rquickjs::Result<()> {
    let domains = network.allowed_domains.clone();
    http.set(
        "__xmlrpcAllowed",
        Func::from(move |location: String| network_url_allowed(&location, &domains)),
    )?;
    let network = network.clone();
    http.set(
        "__request",
        Func::from(
            move |id: u32, method: String, url: String, options: String| -> rquickjs::Result<()> {
                let options = checked_options(&network, &url, &options)?;
                network.start("plugin-http", "HTTP request", move |domains| {
                    let result = perform_http_request(&method, &url, &options, domains);
                    RuntimeCommand::DeliverNetworkResult(id, result)
                })
            },
        ),
    )?;
    Ok(())
}

fn register_http_downloads(
    http: &Object<'_>,
    network: &NetworkWorkerContext,
    files: PluginFiles,
    filesystem_granted: bool,
) -> rquickjs::Result<()> {
    let network = network.clone();
    http.set(
        "__download",
        Func::from(
            move |id: u32,
                  url: String,
                  destination: String,
                  options: String|
                  -> rquickjs::Result<()> {
                let options = checked_options(&network, &url, &options)?;
                if destination.len() > 16 * 1024 || destination.contains('\0') {
                    return Err(JsContext::Http.error("Download destination is invalid"));
                }
                let files = files.clone();
                network.start("plugin-http-download", "HTTP download", move |domains| {
                    let result = perform_http_download(&url, &options, domains)
                        .map_err(super::PluginRuntimeError::from)
                        .and_then(|content| {
                            files
                                .write_download(&destination, &content, filesystem_granted)
                                .map_err(super::PluginRuntimeError::from)
                        });
                    RuntimeCommand::DeliverNetworkDownload(id, result)
                })
            },
        ),
    )?;
    Ok(())
}

fn register_xmlrpc_calls(
    http: &Object<'_>,
    network: &NetworkWorkerContext,
) -> rquickjs::Result<()> {
    let network = network.clone();
    http.set(
        "__xmlrpc",
        Func::from(
            move |id: u32,
                  location: String,
                  method: String,
                  args: String|
                  -> rquickjs::Result<()> {
                network.check_url(&location)?;
                if method.is_empty() || method.len() > 1024 || method.chars().any(char::is_control)
                {
                    return Err(JsContext::Http.error("XML-RPC method name is invalid"));
                }
                if args.len() > MAX_NETWORK_REQUEST_BYTES {
                    return Err(JsContext::Http
                        .error("XML-RPC arguments must be an array no larger than 1 MiB"));
                }
                let args: Vec<serde_json::Value> = serde_json::from_str(&args)
                    .map_err(|error| JsContext::Http.error(error.to_string()))?;
                network.start("plugin-xmlrpc", "XML-RPC call", move |domains| {
                    let result = perform_xmlrpc_call(&location, &method, &args, domains);
                    RuntimeCommand::DeliverXmlRpcResult(id, result)
                })
            },
        ),
    )?;
    Ok(())
}

/// A completed request still owns its slot while waiting for the runtime queue.
/// Dropping a failed spawn or disconnected delivery releases it automatically.
struct NetworkRequestSlot(Arc<AtomicUsize>);

impl NetworkRequestSlot {
    fn acquire(active: Arc<AtomicUsize>) -> Option<Self> {
        active
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < MAX_ACTIVE_NETWORK_REQUESTS).then_some(count + 1)
            })
            .ok()?;
        Some(Self(active))
    }

    fn deliver(self, sender: &SyncSender<RuntimeCommand>, result: RuntimeCommand) {
        // The entry runtime can close while a request is in flight.
        let _ = sender.send(result);
    }
}

impl Drop for NetworkRequestSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn response_backpressure_retains_the_network_slot_until_delivery() {
        let active = Arc::new(AtomicUsize::new(0));
        let mut slots = (0..MAX_ACTIVE_NETWORK_REQUESTS)
            .map(|_| NetworkRequestSlot::acquire(active.clone()).unwrap())
            .collect::<Vec<_>>();
        assert!(NetworkRequestSlot::acquire(active.clone()).is_none());
        let slot = slots.pop().unwrap();
        let (sender, receiver) = mpsc::sync_channel(0);
        let worker = std::thread::spawn(move || {
            slot.deliver(&sender, RuntimeCommand::DeliverNetworkDownload(7, Ok(())));
        });
        assert!(NetworkRequestSlot::acquire(active.clone()).is_none());
        assert!(matches!(
            receiver.recv().unwrap(),
            RuntimeCommand::DeliverNetworkDownload(7, Ok(()))
        ));
        worker.join().unwrap();
        assert!(NetworkRequestSlot::acquire(active.clone()).is_some());
        drop(slots);
        assert_eq!(active.load(Ordering::Acquire), 0);
    }

    #[test]
    fn a_disconnected_runtime_releases_the_network_slot() {
        let active = Arc::new(AtomicUsize::new(0));
        let slot = NetworkRequestSlot::acquire(active.clone()).unwrap();
        let (sender, receiver) = mpsc::sync_channel(0);
        drop(receiver);
        slot.deliver(&sender, RuntimeCommand::DeliverNetworkDownload(7, Ok(())));
        assert_eq!(active.load(Ordering::Acquire), 0);
    }
}
