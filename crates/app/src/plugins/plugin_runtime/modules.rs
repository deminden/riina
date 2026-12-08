//! Package-confined CommonJS loading with per-session limits.
use super::MAX_ENTRY_BYTES;
use super::error::PluginRuntimeError;
use super::js_errors::JsContext;
use rquickjs::{Ctx, Function, Object, Value, function::Func};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
const MAX_REQUIRED_MODULES: usize = 256;
const MAX_REQUIRED_MODULE_BYTES: usize = 16 * 1024 * 1024;
const MAX_REQUIRE_DEPTH: usize = 64;

#[derive(Clone)]
pub(super) struct PluginModuleContext {
    pub(super) root: PathBuf,
    pub(super) entry: PathBuf,
    pub(super) current_files: Arc<Mutex<Vec<PathBuf>>>,
    budget: Arc<Mutex<ModuleLoadBudget>>,
}

#[derive(Default)]
struct ModuleLoadBudget {
    modules: usize,
    bytes: usize,
}

pub(super) fn read_package_script(
    package_root: &Path,
    entry_path: &Path,
) -> Result<(String, PluginModuleContext), PluginRuntimeError> {
    let root = package_root
        .canonicalize()
        .map_err(PluginRuntimeError::failed("Could not open plugin package"))?;
    if !root.is_dir() {
        return Err(PluginRuntimeError::Rejected(
            "Plugin package is not a directory",
        ));
    }
    let entry = resolve_package_file(&root, entry_path).map_err(|error| {
        PluginRuntimeError::EntryUnavailable {
            entry: entry_path.to_path_buf(),
            source: Box::new(error),
        }
    })?;
    let source = read_plugin_script(&entry)?;
    Ok((
        source,
        PluginModuleContext {
            root,
            entry,
            current_files: Arc::new(Mutex::new(Vec::new())),
            budget: Arc::new(Mutex::new(ModuleLoadBudget::default())),
        },
    ))
}

/// Revalidate containment after installation and before each module load.
fn resolve_package_file(root: &Path, entry_path: &Path) -> Result<PathBuf, PluginRuntimeError> {
    let entry = root
        .join(entry_path)
        .canonicalize()
        .map_err(PluginRuntimeError::Io)?;
    if !entry.starts_with(root) || !entry.is_file() {
        return Err(PluginRuntimeError::OutsidePackage(entry_path.to_path_buf()));
    }
    Ok(entry)
}

fn read_plugin_script(entry: &Path) -> Result<String, PluginRuntimeError> {
    let length = fs::metadata(entry)
        .map_err(PluginRuntimeError::failed("Could not inspect plugin entry"))?
        .len();
    if length > MAX_ENTRY_BYTES as u64 {
        return Err(PluginRuntimeError::Rejected(
            "Plugin entry exceeds the 1 MiB execution limit",
        ));
    }
    let bytes = read_bounded_plugin_file(entry, "Plugin entry")?;
    let source = std::str::from_utf8(&bytes)
        .map_err(|_| PluginRuntimeError::Rejected("Plugin entry is not valid UTF-8"))?;
    Ok(source.to_owned())
}

fn read_bounded_plugin_file(
    path: &Path,
    label: &'static str,
) -> Result<Vec<u8>, PluginRuntimeError> {
    let read_error = |source| PluginRuntimeError::ReadFile { label, source };
    let file = fs::File::open(path).map_err(read_error)?;
    let mut bytes = Vec::new();
    file.take((MAX_ENTRY_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(read_error)?;
    if bytes.len() > MAX_ENTRY_BYTES {
        return Err(PluginRuntimeError::FileTooLarge(label));
    }
    Ok(bytes)
}

fn load_plugin_module<'js>(
    ctx: Ctx<'js>,
    package: &PluginModuleContext,
    requested_path: &str,
) -> Result<Option<(String, Value<'js>)>, PluginRuntimeError> {
    if requested_path.is_empty() || requested_path.len() > 4096 {
        return Ok(None);
    }
    let (base_file, depth) = {
        let current_files = package
            .current_files
            .lock()
            .map_err(|_| PluginRuntimeError::Poisoned("Plugin module path stack was poisoned"))?;
        let Some(base_file) = current_files.last().cloned() else {
            return Ok(None);
        };
        (base_file, current_files.len())
    };
    if depth >= MAX_REQUIRE_DEPTH {
        return Err(PluginRuntimeError::Rejected(
            "Plugin module nesting exceeds the 64-file limit",
        ));
    }
    let Some(parent) = base_file.parent() else {
        return Ok(None);
    };
    let requested = Path::new(requested_path);
    let Ok(module_path) = parent.join(requested).canonicalize() else {
        return Ok(None);
    };
    if !module_path.starts_with(&package.root) || !module_path.is_file() {
        return Ok(None);
    }
    let metadata = fs::metadata(&module_path).map_err(PluginRuntimeError::Io)?;
    if metadata.len() > MAX_ENTRY_BYTES as u64 {
        return Err(PluginRuntimeError::Rejected(
            "Plugin module exceeds the 1 MiB file limit",
        ));
    }
    let bytes = read_bounded_plugin_file(&module_path, "Plugin module")?;
    let source = std::str::from_utf8(&bytes)
        .map_err(|_| PluginRuntimeError::Rejected("Plugin module is not valid UTF-8"))?;
    {
        let mut budget = package
            .budget
            .lock()
            .map_err(|_| PluginRuntimeError::Poisoned("Plugin module load budget was poisoned"))?;
        if budget.modules >= MAX_REQUIRED_MODULES
            || budget.bytes.saturating_add(bytes.len()) > MAX_REQUIRED_MODULE_BYTES
        {
            return Err(PluginRuntimeError::Rejected(
                "Plugin module load budget exceeded",
            ));
        }
        budget.modules += 1;
        budget.bytes += bytes.len();
    }
    let canonical_path = fs::canonicalize(&module_path).map_err(PluginRuntimeError::Io)?;
    if !canonical_path.starts_with(&package.root) {
        return Ok(None);
    }

    let mut current_files = package
        .current_files
        .lock()
        .map_err(|_| PluginRuntimeError::Poisoned("Plugin module path stack was poisoned"))?;
    current_files.push(canonical_path.clone());
    drop(current_files);

    let wrapped_source = format!("(function(module) {{\n{source}\nreturn module.exports;\n}})");
    let evaluated = (|| -> rquickjs::Result<Value<'js>> {
        let function: Function<'js> = ctx.eval(wrapped_source.as_str())?;
        let module = Object::new(ctx.clone())?;
        function.call((module,))
    })();

    // Keep failed module ancestry unavailable to subsequent require() calls.
    if let Ok(mut current_files) = package.current_files.lock() {
        current_files.pop();
    }
    let exports = evaluated.map_err(|error| PluginRuntimeError::Script(error.to_string()))?;
    Ok(Some((
        canonical_path.to_string_lossy().into_owned(),
        exports,
    )))
}

pub(super) fn install<'js>(
    ctx: Ctx<'js>,
    module_context: Option<PluginModuleContext>,
) -> rquickjs::Result<()> {
    let globals = ctx.globals();
    if let Some(module_context) = module_context {
        globals.set(
            "__riinaRequire",
            Func::from(
                move |ctx: Ctx, path: String| -> rquickjs::Result<Option<String>> {
                    let Some((canonical_path, exports)) =
                        load_plugin_module(ctx.clone(), &module_context, &path)
                            .map_err(|error| JsContext::PackageModule.error(error))?
                    else {
                        return Ok(None);
                    };
                    ctx.globals().set("__riinaRequiredModule", exports)?;
                    Ok(Some(canonical_path))
                },
            ),
        )?;
        ctx.eval::<(), _>(
            r#"(() => {
            const cache = new Map();
            const requireNative = __riinaRequire;
            globalThis.require = path => {
                const requestedPath = String(path);
                if (cache.has(requestedPath)) return cache.get(requestedPath);
                const modulePath = requireNative(requestedPath);
                if (modulePath == null) return undefined;
                const module = globalThis.__riinaRequiredModule;
                delete globalThis.__riinaRequiredModule;
                cache.set(modulePath, module);
                cache.set(requestedPath, module);
                return module;
            };
            delete globalThis.__riinaRequire;
        })();"#,
        )?;
    }
    Ok(())
}
