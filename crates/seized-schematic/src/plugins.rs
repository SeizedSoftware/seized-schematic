//! Plugins (ADR-0096; API-001…004, SYS-005, AUTO-055): WebAssembly core modules run by
//! `wasmi`, talking to the program through JSON in their linear memory. A plugin's call to
//! the host traps; the calling thread serves it with the state (the framework layer of
//! `host_api`) and resumes the plugin, so plugins run on the one API thread.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use seized_core::action::{ActionContext, ActionDef, ActionError, Param};
use seized_core::value::Value;
use seized_store::system_log::{Severity, modules};
use serde::Deserialize;
use serde_json::json;
use wasmi::{
    Caller, Config, Engine, Instance, Linker, Module, ResumableCall, Store, StoreLimits,
    StoreLimitsBuilder, Val, ValType,
};

use crate::host_api::{Reply, Request};
use crate::state::AppState;

/// The component this module logs as (ECA-032).
const LOG_COMPONENT: &str = "Plugins";

/// The API version this program offers (SYS-005). A plugin built against a newer one is
/// refused; older ones load while the ABI stays compatible.
///
/// Version 2 added the manifest's checks, interactions, ribbon commands and XML processors
/// (ADR-0220). Version 3 added large, split and drop-down buttons to the ribbon groups.
pub const PLUGIN_API_VERSION: i32 = 3;

/// The indexed user setting listing the plugin files loaded at every start.
pub const LOADED_SETTING: &str = "user.plugins.loaded";

/// Overload priority of plugin actions: that of scripts, above the built-in ones.
pub const PRIORITY: i32 = crate::scripting::PRIORITY;

/// Interpreter steps one call may take before it is stopped.
const FUEL_PER_CALL: u64 = 2_000_000_000;

/// How far a plugin's memory and tables may grow: a plugin that asks for more gets the
/// failure WebAssembly defines for it, and the program keeps its memory.
const MAX_MEMORY: usize = 256 << 20;
const MAX_TABLE: usize = 1 << 20;

/// What a plugin's manifest declares (ADR-0096).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Manifest {
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// Loaded at every start (API-002's register answer).
    #[serde(default = "yes")]
    pub autoload: bool,
    #[serde(default)]
    pub actions: Vec<ActionDecl>,
    #[serde(default)]
    pub menu: Vec<MenuItem>,
    #[serde(default)]
    pub events: Vec<String>,
    /// The areas whose Plugins menu offers its menu items (HLIB-073): `library`, `workspace`;
    /// none: the plug-in manager only.
    #[serde(default)]
    pub modules: Vec<String>,
    /// The configurator's native methods it implements (ECT-005), each by one of its actions.
    #[serde(default)]
    pub methods: Vec<MethodDecl>,
    /// What it adds to check runs, the editor, the ribbon and XML files (ADR-0220).
    #[serde(default)]
    pub verifications: Vec<crate::plugin_contributions::VerificationDecl>,
    /// Checks of a harness document whose findings are listed as tasks (HWS-037).
    #[serde(default)]
    pub tasks: Vec<crate::plugin_contributions::VerificationDecl>,
    #[serde(default)]
    pub interactions: Vec<crate::plugin_contributions::InteractionDecl>,
    #[serde(default)]
    pub ribbon: Vec<crate::plugin_contributions::RibbonDecl>,
    #[serde(default)]
    pub xml_processors: Vec<crate::plugin_contributions::XmlDecl>,
}

/// A native configurator method a plugin registers (ECT-005, ADR-0181 amendment T11.53):
/// the class or command offering it, its name, argument types and static flag, which must
/// agree with the model's method, and the plugin action implementing it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MethodDecl {
    #[serde(rename = "type")]
    pub owner: String,
    pub name: String,
    #[serde(default)]
    pub arguments: Vec<String>,
    #[serde(default, rename = "static")]
    pub is_static: bool,
    pub action: String,
}

impl MethodDecl {
    pub fn registration(&self) -> seized_core::config_method::Registration {
        seized_core::config_method::Registration {
            owner: self.owner.clone(),
            method: self.name.clone(),
            arguments: self.arguments.clone(),
            is_static: self.is_static,
        }
    }
}

/// The folder whose plugins load at every start without being listed (ECT-006), under the
/// configuration folder.
pub const DROPINS_DIR: &str = "dropins";

/// The areas a plug-in may name as its target modules (HLIB-073).
pub const MODULES: [(&str, &str); 5] = [
    ("library", "Library editor"),
    ("workspace", "Workspace"),
    ("nailboard", "Nailboards"),
    ("cable_drawing", "Cable drawings"),
    ("report", "Reports"),
];

/// Whether `path` is on a network share (HLIB-073: plug-ins load from local storage only):
/// a UNC path (`\\server\share`, `//server/share`), a URL, or a mapped drive or folder.
pub fn on_network_share(path: &Path) -> bool {
    let s = path.to_string_lossy();
    s.starts_with("\\\\") || s.starts_with("//") || s.contains("://") || mounted_from_network(path)
}

/// Whether a network drive letter is where `path` lies.
#[cfg(windows)]
fn mounted_from_network(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    /// `DRIVE_REMOTE` of the Windows API.
    const REMOTE: u32 = 4;
    // A canonical path would be a UNC path only for some shares: the letter is asked for.
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let Some(Component::Prefix(p)) = full.components().next() else {
        return false;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = p.kind() else {
        return false;
    };
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: `root` is a string ending in zero that lives through the call.
    unsafe { GetDriveTypeW(root.as_ptr()) == REMOTE }
}

/// Whether the file system mounted where `path` lies comes over the network, where the
/// system lists its mounts in `/proc/mounts` (Linux).
#[cfg(not(windows))]
fn mounted_from_network(path: &Path) -> bool {
    let Ok(mounts) = std::fs::read_to_string("/proc/mounts") else {
        return false;
    };
    let full = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    network_mount(&mounts, &full)
}

/// Whether the innermost of `mounts` (lines of `/proc/mounts`) holding `path` is of a
/// network file system.
#[cfg(not(windows))]
fn network_mount(mounts: &str, path: &Path) -> bool {
    const NETWORK: [&str; 9] = [
        "nfs",
        "nfs4",
        "cifs",
        "smb3",
        "smbfs",
        "afs",
        "davfs",
        "ceph",
        "fuse.sshfs",
    ];
    mounts
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let (_, at, kind) = (f.next()?, f.next()?, f.next()?);
            // Blanks in the folder's name are written as octal escapes.
            Some((at.replace("\\040", " "), kind))
        })
        .filter(|(at, _)| path.starts_with(at))
        // The last of equally long ones was mounted over the others.
        .max_by_key(|(at, _)| at.len())
        .is_some_and(|(_, kind)| NETWORK.contains(&kind))
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ActionDecl {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub params: Vec<ParamDecl>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ParamDecl {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub default: String,
    #[serde(default)]
    pub values: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MenuItem {
    pub label: String,
    pub action: String,
}

/// The host side of a plugin's store: the reply its last request is waiting to take, and
/// what the plugin may use.
#[derive(Debug)]
struct HostData {
    reply: Vec<u8>,
    limits: StoreLimits,
}

impl Default for HostData {
    fn default() -> Self {
        HostData {
            reply: Vec::new(),
            limits: StoreLimitsBuilder::new()
                .memory_size(MAX_MEMORY)
                .table_elements(MAX_TABLE)
                .build(),
        }
    }
}

/// The `len` bytes at `ptr` of a plugin's memory; none when they do not lie in it. The
/// plugin chooses both, so nothing is allocated before they are checked.
fn bytes_at(memory: &[u8], ptr: u32, len: u32) -> Option<Vec<u8>> {
    let start = ptr as usize;
    memory
        .get(start..start.checked_add(len as usize)?)
        .map(<[u8]>::to_vec)
}

const OUTSIDE: &str = "the plugin names bytes outside its memory";

/// A request trapping out of a plugin, for the calling thread to serve.
#[derive(Debug)]
struct HostCall(Vec<u8>);

impl fmt::Display for HostCall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("plugin request")
    }
}

impl wasmi::errors::HostError for HostCall {}

/// A loaded plugin.
pub struct Plugin {
    pub path: PathBuf,
    pub manifest: Manifest,
    /// The API version it was built against.
    pub api: i32,
    /// Loaded from the drop-in folder (ECT-006) rather than the list of loaded plugins.
    pub dropin: bool,
    store: Store<HostData>,
    instance: Instance,
}

impl fmt::Debug for Plugin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Plugin")
            .field("path", &self.path)
            .field("manifest", &self.manifest)
            .field("api", &self.api)
            .finish_non_exhaustive()
    }
}

/// Shared by the program and the actions a plugin registered.
pub type PluginRef = Rc<RefCell<Plugin>>;

fn unpack(v: i64) -> (u32, u32) {
    ((v as u64 >> 32) as u32, v as u64 as u32)
}

fn memory_of(caller: &Caller<'_, HostData>) -> Result<wasmi::Memory, wasmi::Error> {
    caller
        .get_export("memory")
        .and_then(wasmi::Extern::into_memory)
        .ok_or_else(|| wasmi::Error::new("the plugin exports no memory"))
}

/// The two host imports of the ABI: `request` traps with the request for the calling thread,
/// `take_reply` copies the stored reply into the plugin's memory.
fn linker(engine: &Engine) -> Result<Linker<HostData>, String> {
    let mut linker = Linker::<HostData>::new(engine);
    linker
        .func_wrap(
            "seized",
            "request",
            |caller: Caller<'_, HostData>, ptr: i32, len: i32| -> Result<i32, wasmi::Error> {
                let memory = memory_of(&caller)?;
                let request = bytes_at(memory.data(&caller), ptr as u32, len as u32)
                    .ok_or_else(|| wasmi::Error::new(OUTSIDE))?;
                Err(wasmi::Error::host(HostCall(request)))
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            "seized",
            "take_reply",
            |mut caller: Caller<'_, HostData>, ptr: i32| -> Result<(), wasmi::Error> {
                let memory = memory_of(&caller)?;
                let reply = std::mem::take(&mut caller.data_mut().reply);
                memory
                    .write(&mut caller, ptr as u32 as usize, &reply)
                    .map_err(|e| wasmi::Error::new(e.to_string()))
            },
        )
        .map_err(|e| e.to_string())?;
    Ok(linker)
}

impl Plugin {
    /// Instantiates the plugins in `bytes` (a `.wasm` binary) and reads their API version and
    /// manifests: one, or a list for a file holding several (HLIB-073), each of which gets an
    /// instance of its own. A plugin built against a newer API is refused before anything else of it
    /// runs (SYS-005).
    pub fn instantiate(path: &Path, bytes: &[u8]) -> Result<Vec<Plugin>, String> {
        let (first, manifests) = Plugin::instance(path, bytes)?;
        let mut first = Some(first);
        let mut out = Vec::new();
        for m in manifests {
            let mut plugin = match first.take() {
                Some(p) => p,
                None => Plugin::instance(path, bytes)?.0,
            };
            plugin.manifest = m;
            plugin.check_manifest()?;
            out.push(plugin);
        }
        if out.is_empty() {
            return Err(format!("{}: the manifest names no plugin", path.display()));
        }
        Ok(out)
    }

    /// One instance of the module in `bytes`, with the manifests it declares.
    fn instance(path: &Path, bytes: &[u8]) -> Result<(Plugin, Vec<Manifest>), String> {
        let file = path.display();
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, bytes).map_err(|e| format!("{file}: {e}"))?;
        let mut store = Store::new(&engine, HostData::default());
        store.limiter(|d| &mut d.limits);
        store
            .set_fuel(FUEL_PER_CALL)
            .map_err(|e| format!("{file}: {e}"))?;
        let instance = linker(&engine)?
            .instantiate_and_start(&mut store, &module)
            .map_err(|e| format!("{file}: {e}"))?;
        let mut plugin = Plugin {
            path: path.to_path_buf(),
            manifest: Manifest::default(),
            api: 0,
            dropin: false,
            store,
            instance,
        };
        let api = match plugin.call_plain("seized_api_version", &[])? {
            Some(Val::I32(v)) => v,
            _ => return Err(format!("{file}: it exports no seized_api_version")),
        };
        if api > PLUGIN_API_VERSION {
            return Err(format!(
                "{file} needs API version {api}; this Seized Schematic offers {PLUGIN_API_VERSION}"
            ));
        }
        plugin.api = api;
        let manifest = match plugin.call_plain("seized_manifest", &[])? {
            Some(Val::I64(v)) => plugin.read_packed(v)?,
            _ => return Err(format!("{file}: it exports no seized_manifest")),
        };
        // The kind is told by the first character: an untagged enumeration would hide what is
        // wrong with a manifest.
        let bad = |e: serde_json::Error| format!("{file}: the manifest: {e}");
        let manifests = if manifest.trim_ascii_start().starts_with(b"[") {
            serde_json::from_slice(&manifest).map_err(bad)?
        } else {
            vec![serde_json::from_slice(&manifest).map_err(bad)?]
        };
        Ok((plugin, manifests))
    }

    fn check_manifest(&self) -> Result<(), String> {
        let file = self.path.display();
        if self.manifest.name.trim().is_empty() {
            return Err(format!("{file}: the manifest names no plugin"));
        }
        self.manifest
            .check_contributions()
            .map_err(|e| format!("{file}: {e}"))?;
        for m in &self.manifest.methods {
            if !self.manifest.actions.iter().any(|a| a.id == m.action) {
                return Err(format!(
                    "{file}: the method {}.{} names the action {}, which the manifest does not declare",
                    m.owner, m.name, m.action
                ));
            }
        }
        Ok(())
    }

    pub fn name(&self) -> &str {
        &self.manifest.name
    }

    fn memory(&self) -> Result<wasmi::Memory, String> {
        self.instance
            .get_memory(&self.store, "memory")
            .ok_or_else(|| format!("{}: it exports no memory", self.path.display()))
    }

    fn read_packed(&self, packed: i64) -> Result<Vec<u8>, String> {
        let (ptr, len) = unpack(packed);
        bytes_at(self.memory()?.data(&self.store), ptr, len)
            .ok_or_else(|| format!("{}: {OUTSIDE}", self.path.display()))
    }

    /// Copies `data` into memory the plugin allocates; returns its pointer and length.
    fn write_in(&mut self, data: &[u8]) -> Result<(i32, i32), String> {
        let len = i32::try_from(data.len()).map_err(|_| "the data is too large".to_string())?;
        let ptr = match self.call_plain("seized_alloc", &[Val::I32(len)])? {
            Some(Val::I32(p)) => p,
            _ => {
                return Err(format!(
                    "{}: it exports no seized_alloc",
                    self.path.display()
                ));
            }
        };
        let memory = self.memory()?;
        memory
            .write(&mut self.store, ptr as u32 as usize, data)
            .map_err(|e| e.to_string())?;
        Ok((ptr, len))
    }

    /// Calls export `name` where no request to the host is expected; none when the plugin
    /// lacks it.
    fn call_plain(&mut self, name: &str, args: &[Val]) -> Result<Option<Val>, String> {
        let Some(func) = self.instance.get_func(&self.store, name) else {
            return Ok(None);
        };
        self.store
            .set_fuel(FUEL_PER_CALL)
            .map_err(|e| e.to_string())?;
        let mut out = vec![Val::I32(0); func.ty(&self.store).results().len()];
        func.call(&mut self.store, args, &mut out)
            .map_err(|e| format!("{}::{name}: {e}", self.manifest.name))?;
        Ok(out.into_iter().next())
    }
}

/// One item of the plug-in conformance checklist (ECT-004): what was checked and, when it
/// does not conform, why.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub item: &'static str,
    pub problem: Option<String>,
}

/// The host functions the ABI offers: module `seized`, name, parameters and results.
const HOST_IMPORTS: [(&str, &[ValType], &[ValType]); 2] = [
    ("request", &[ValType::I32, ValType::I32], &[ValType::I32]),
    ("take_reply", &[ValType::I32], &[]),
];

/// Whether `stem` follows the naming convention `<Company>.SeizedPlugin.<Name>`, the
/// company possibly a reversed domain (`com.acme.SeizedPlugin.Tools`).
fn conventional_name(stem: &str) -> bool {
    let parts: Vec<&str> = stem.split('.').collect();
    let ident = |p: &&str| {
        p.chars().next().is_some_and(char::is_alphabetic)
            && p.chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    };
    parts.iter().all(ident)
        && parts
            .iter()
            .position(|p| *p == "SeizedPlugin")
            .is_some_and(|k| k > 0 && k + 1 < parts.len())
}

/// Checks plug-in file `path` against the conventions (ECT-004, `seized-schematic-cli plugin
/// check`): its name; only the host's imports, so it loads without unresolved ones and
/// without an execution environment such as WASI; the required exports with their
/// signatures; its API version and manifest; and, for a plug-in of native methods, no UI
/// contributions. Every item is reported; later ones that depend on a failed one are left
/// out.
pub fn check_plugin_file(path: &Path) -> Vec<Check> {
    let mut out = Vec::new();
    let mut check = |item: &'static str, problem: Option<String>| {
        let ok = problem.is_none();
        out.push(Check { item, problem });
        ok
    };
    let stem = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix(".wasm"));
    check(
        "File name",
        (!stem.is_some_and(conventional_name)).then(|| {
            "name it <Company>.SeizedPlugin.<Name>.wasm (the company may be a reversed domain)"
                .to_string()
        }),
    );
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            check("WebAssembly module", Some(e.to_string()));
            return out;
        }
    };
    let engine = Engine::default();
    let module = match Module::new(&engine, &bytes) {
        Ok(m) => m,
        Err(e) => {
            check("WebAssembly module", Some(e.to_string()));
            return out;
        }
    };
    check("WebAssembly module", None);
    let unresolved: Vec<String> = module
        .imports()
        .filter(|i| {
            let wasmi::ExternType::Func(f) = i.ty() else {
                return true;
            };
            i.module() != "seized"
                || !HOST_IMPORTS
                    .iter()
                    .any(|(n, p, r)| *n == i.name() && f.params() == *p && f.results() == *r)
        })
        .map(|i| format!("{}.{}", i.module(), i.name()))
        .collect();
    let imports_ok = check(
        "Imports",
        (!unresolved.is_empty()).then(|| {
            format!(
                "unresolved: {}; a plug-in runs without an execution environment (no WASI) and \
                 may import only seized.request(i32, i32) -> i32 and seized.take_reply(i32)",
                unresolved.join(", ")
            )
        }),
    );
    let export = |name: &str| {
        module
            .exports()
            .find_map(|e| (e.name() == name).then(|| e.ty().clone()))
    };
    let func = |name: &str, params: &[ValType], results: &[ValType]| -> Option<String> {
        match export(name) {
            Some(wasmi::ExternType::Func(f)) if f.params() == params && f.results() == results => {
                None
            }
            Some(_) => Some(format!("{name} has the wrong signature")),
            None => Some(format!("{name} is missing")),
        }
    };
    let mut missing: Vec<String> = [
        func("seized_alloc", &[ValType::I32], &[ValType::I32]),
        func("seized_api_version", &[], &[ValType::I32]),
        func("seized_manifest", &[], &[ValType::I64]),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !matches!(export("memory"), Some(wasmi::ExternType::Memory(_))) {
        missing.insert(0, "memory is missing".into());
    }
    let exports_ok = check(
        "Required exports",
        (!missing.is_empty()).then(|| missing.join("; ")),
    );
    if !(imports_ok && exports_ok) {
        return out;
    }
    let plugins = match Plugin::instantiate(path, &bytes) {
        Ok(p) => p,
        Err(e) => {
            check("API version and manifest", Some(e));
            return out;
        }
    };
    check("API version and manifest", None);
    let manifests = || plugins.iter().map(|p| &p.manifest);
    let mut wanted = Vec::new();
    if manifests().any(|m| !m.actions.is_empty()) {
        wanted.extend(func(
            "seized_action",
            &[ValType::I32, ValType::I32, ValType::I32, ValType::I32],
            &[ValType::I64],
        ));
    }
    if manifests().any(|m| !m.events.is_empty()) {
        wanted.extend(func(
            "seized_event",
            &[ValType::I32, ValType::I32],
            &[ValType::I32],
        ));
    }
    check(
        "Exports for what the manifest declares",
        (!wanted.is_empty()).then(|| wanted.join("; ")),
    );
    let native: Vec<&Manifest> = manifests().filter(|m| !m.methods.is_empty()).collect();
    if !native.is_empty() {
        let mut problems = Vec::new();
        for m in native {
            if !(m.menu.is_empty() && m.ribbon.is_empty() && m.interactions.is_empty()) {
                problems.push(
                    "a plug-in of native methods declares no menu items, ribbon commands or \
                 interactions"
                        .to_string(),
                );
            }
            for d in &m.methods {
                if d.owner.trim().is_empty() || !d.owner.contains('.') {
                    problems.push(format!(
                        "{}: the type is the absolute name of a class or command",
                        d.name
                    ));
                }
                if d.arguments.iter().any(|a| a.trim().is_empty()) {
                    problems.push(format!("{}.{}: an argument type is empty", d.owner, d.name));
                }
            }
        }
        check(
            "Native methods",
            (!problems.is_empty()).then(|| problems.join("; ")),
        );
    }
    out
}

/// A plugin request as JSON (ADR-0096).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum JsonRequest {
    Execute {
        action: String,
        #[serde(default)]
        params: BTreeMap<String, String>,
    },
    GetSetting {
        name: String,
        #[serde(default)]
        index: usize,
    },
    SetSetting {
        name: String,
        #[serde(default)]
        index: usize,
        value: serde_json::Value,
    },
    Selection,
    Schemes {
        group: String,
    },
    Message {
        #[serde(default)]
        severity: String,
        text: String,
    },
}

fn to_request(bytes: &[u8]) -> Result<Request, String> {
    let r: JsonRequest =
        serde_json::from_slice(bytes).map_err(|e| format!("a malformed request: {e}"))?;
    Ok(match r {
        JsonRequest::Execute { action, params } => {
            Request::Execute(action, params.into_iter().collect())
        }
        JsonRequest::GetSetting { name, index } => Request::GetSetting(name, index),
        JsonRequest::SetSetting { name, index, value } => {
            let value = match value {
                serde_json::Value::Bool(b) => Value::Bool(b),
                serde_json::Value::Number(n) => match n.as_i64() {
                    Some(i) => Value::Int(i),
                    None => Value::Dec(n.as_f64().unwrap_or_default()),
                },
                serde_json::Value::String(s) => Value::Text(s),
                other => return Err(format!("a setting value cannot be {other}")),
            };
            Request::SetSetting(name, index, value)
        }
        JsonRequest::Selection => Request::Selection,
        JsonRequest::Schemes { group } => Request::Schemes(group),
        JsonRequest::Message { severity, text } => Request::Message(
            match severity.as_str() {
                "warning" => Severity::Warning,
                "error" => Severity::Error,
                _ => Severity::Note,
            },
            text,
        ),
    })
}

fn to_json(reply: Reply) -> serde_json::Value {
    let ok = |v| json!({ "ok": v });
    let err = |e: String| json!({ "error": e });
    match reply {
        Reply::Context(Ok(c)) => ok(json!(
            c.params()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>()
        )),
        Reply::Setting(Ok(v)) => ok(json!(seized_core::settings::value_text(&v))),
        Reply::Done(Ok(())) => ok(serde_json::Value::Null),
        Reply::Selection(s) => ok(json!({
            "project": s.project.map(|p| p.display().to_string()),
            "pages": s.pages.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "objects": s.objects.iter().map(ToString::to_string).collect::<Vec<_>>(),
        })),
        Reply::Schemes(Ok((names, active))) => ok(json!({ "schemes": names, "active": active })),
        Reply::Context(Err(e))
        | Reply::Schemes(Err(e))
        | Reply::Setting(Err(e))
        | Reply::Done(Err(e))
        | Reply::Method(Err(e)) => err(e),
        Reply::Method(Ok(_)) => err("plugins ask for no method data".into()),
    }
}

impl AppState {
    /// Calls export `name` of `plugin` with `args`, serving the requests it makes
    /// (ADR-0096); none when the plugin lacks the export. A plugin already running (an
    /// action of its own run from inside it) is refused: one call at a time.
    fn call_plugin(
        &mut self,
        plugin: &PluginRef,
        name: &str,
        args: impl FnOnce(&mut Plugin) -> Result<Vec<Val>, String>,
    ) -> Result<Option<Val>, String> {
        let mut guard = plugin
            .try_borrow_mut()
            .map_err(|_| "the plugin is already running".to_string())?;
        let p = &mut *guard;
        let Some(func) = p.instance.get_func(&p.store, name) else {
            return Ok(None);
        };
        let args = args(p)?;
        let label = format!("{}::{name}", p.manifest.name);
        p.store.set_fuel(FUEL_PER_CALL).map_err(|e| e.to_string())?;
        let mut out = vec![Val::I32(0); func.ty(&p.store).results().len()];
        let mut call = func.call_resumable(&mut p.store, &args, &mut out);
        loop {
            match call.map_err(|e| format!("{label}: {e}"))? {
                ResumableCall::Finished => return Ok(out.into_iter().next()),
                ResumableCall::OutOfFuel(_) => {
                    return Err(format!("{label}: stopped, it ran too long"));
                }
                ResumableCall::HostTrap(invocation) => {
                    let Some(HostCall(bytes)) = invocation.host_error().downcast_ref::<HostCall>()
                    else {
                        return Err(format!("{label}: {}", invocation.host_error()));
                    };
                    let reply = match to_request(bytes) {
                        Ok(r) => to_json(self.serve_request(modules::PLUGINS, r)),
                        Err(e) => json!({ "error": e }),
                    };
                    let reply = reply.to_string().into_bytes();
                    let len = reply.len() as i32;
                    p.store.data_mut().reply = reply;
                    call = invocation.resume(&mut p.store, &[Val::I32(len)], &mut out);
                }
            }
        }
    }

    /// Calls lifecycle callback `name` (API-002): missing or 0 is success.
    fn plugin_callback(&mut self, plugin: &PluginRef, name: &str) -> Result<(), String> {
        match self.call_plugin(plugin, name, |_| Ok(Vec::new()))? {
            None | Some(Val::I32(0)) => Ok(()),
            Some(v) => Err(format!(
                "{}::{name} failed ({v:?})",
                plugin.borrow().manifest.name
            )),
        }
    }

    /// Runs action `id` a plugin declared, with context `c`; the plugin's result
    /// parameters go into `c`.
    pub(crate) fn run_plugin_action(
        &mut self,
        plugin: &PluginRef,
        id: &str,
        c: &mut ActionContext,
    ) -> Result<(), String> {
        let context = serde_json::to_vec(
            &c.params()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>(),
        )
        .map_err(|e| e.to_string())?;
        let result = self.call_plugin(plugin, "seized_action", |p| {
            let (np, nl) = p.write_in(id.as_bytes())?;
            let (cp, cl) = p.write_in(&context)?;
            Ok(vec![Val::I32(np), Val::I32(nl), Val::I32(cp), Val::I32(cl)])
        })?;
        let Some(Val::I64(packed)) = result else {
            return Err(format!(
                "{} exports no seized_action",
                plugin.borrow().manifest.name
            ));
        };
        let bytes = plugin.borrow().read_packed(packed)?;
        #[derive(Deserialize)]
        struct Outcome {
            #[serde(default)]
            params: BTreeMap<String, String>,
            error: Option<String>,
        }
        let outcome: Outcome =
            serde_json::from_slice(&bytes).map_err(|e| format!("{id}: a malformed result: {e}"))?;
        if let Some(e) = outcome.error {
            return Err(e);
        }
        for (k, v) in outcome.params {
            c.set(&k, v);
        }
        Ok(())
    }

    /// Loads plugin file `path` (API-002, API-004): version checked, registered, initialised
    /// and its actions offered; listed for loading at every start when it autoloads. A
    /// plugin of the same name already loaded is refused.
    pub fn load_plugin(&mut self, path: &Path) -> Result<(), String> {
        if on_network_share(path) {
            return Err(format!(
                "{}: plug-ins load from local storage only, not from a network share",
                path.display()
            ));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let plugins = Plugin::instantiate(path, &bytes)?;
        // All of a file's plugins are checked before the first one starts.
        for plugin in &plugins {
            if let Some(other) = self
                .plugins
                .iter()
                .find(|p| p.borrow().name() == plugin.name())
            {
                return Err(format!(
                    "a plugin named {} is loaded already from {}",
                    plugin.name(),
                    other.borrow().path.display()
                ));
            }
            self.check_plugin_methods(plugin)?;
        }
        for plugin in plugins {
            let plugin = Rc::new(RefCell::new(plugin));
            self.plugin_callback(&plugin, "seized_on_register")?;
            self.start_plugin(plugin)?;
        }
        self.store_loaded_plugins()
    }

    /// Checks the native methods `plugin` registers against the open model (ECT-005): each
    /// must match the model's method. Without a model there is nothing to check yet; opening
    /// one checks them then ([`AppState::check_native_registrations`]).
    fn check_plugin_methods(&self, plugin: &Plugin) -> Result<(), String> {
        let Some(doc) = self.config_doc() else {
            return Ok(());
        };
        let errors: Vec<String> = plugin
            .manifest
            .methods
            .iter()
            .filter_map(|m| {
                seized_core::config_method::check_registration(doc, &m.registration()).err()
            })
            .collect();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "{} is refused: {}",
                plugin.path.display(),
                errors.join("; ")
            ))
        }
    }

    /// Checks every loaded plugin's native methods against the model just opened (ECT-005);
    /// a mismatch goes to the message log, and running that method fails with it.
    pub(crate) fn check_native_registrations(&mut self) {
        let Some(doc) = self.config_doc() else {
            return;
        };
        let errors: Vec<String> = self
            .plugins
            .iter()
            .flat_map(|p| {
                let p = p.borrow();
                p.manifest
                    .methods
                    .iter()
                    .filter_map(|m| {
                        seized_core::config_method::check_registration(doc, &m.registration())
                            .err()
                            .map(|e| format!("{}: {e}", p.name()))
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        for e in errors {
            self.log_config(
                LOG_COMPONENT,
                seized_core::config_log::Severity::Error,
                &e,
                None,
            );
        }
    }

    /// The plugin action implementing native method `method` of the model `doc` (ECT-005),
    /// none when no plugin registers it; an error when the registration does not match.
    pub(crate) fn native_registration(
        &self,
        doc: &seized_core::object::Document,
        method: &seized_core::object::Object,
    ) -> Option<Result<String, String>> {
        let owner = seized_core::config_model::absolute_name(doc, method.parent?);
        let name = seized_core::config_model::name(method);
        let decl = self.plugins.iter().find_map(|p| {
            p.borrow()
                .manifest
                .methods
                .iter()
                .find(|m| m.owner == owner && m.name == name)
                .cloned()
        })?;
        Some(
            seized_core::config_method::check_registration(doc, &decl.registration())
                .map(|_| decl.action),
        )
    }

    /// The drop-in folder (ECT-006).
    pub fn dropins_dir(&self) -> PathBuf {
        self.config.root.join(DROPINS_DIR)
    }

    /// Initialises a plugin and offers its actions.
    fn start_plugin(&mut self, plugin: PluginRef) -> Result<(), String> {
        self.plugin_callback(&plugin, "seized_on_init")?;
        if self.gui_started {
            self.plugin_callback(&plugin, "seized_on_init_gui")?;
        }
        self.plugins.push(Rc::clone(&plugin));
        self.registry_changes
            .push(crate::scripting::RegistryChange::AddPlugin(plugin));
        self.apply_registry_changes();
        Ok(())
    }

    /// Unloads plugin `name` (the manifest name or the file title; API-004): its
    /// unregister callback runs and its actions go. With `internal` it goes even when that
    /// callback fails.
    pub fn unload_plugin(&mut self, name: &str, internal: bool) -> Result<(), String> {
        let plugin = self
            .plugins
            .iter()
            .find(|p| {
                let p = p.borrow();
                p.name() == name
                    || p.path
                        .file_stem()
                        .is_some_and(|s| s.to_string_lossy() == name)
            })
            .cloned()
            .ok_or_else(|| format!("no plugin {name} is loaded"))?;
        if let Err(e) = self.plugin_callback(&plugin, "seized_on_unregister") {
            if !internal {
                return Err(e);
            }
            self.log_message(modules::PLUGINS, 2, Severity::Warning, &e, None);
        }
        self.plugins.retain(|p| !Rc::ptr_eq(p, &plugin));
        self.registry_changes
            .push(crate::scripting::RegistryChange::RemovePlugin(plugin));
        self.apply_registry_changes();
        self.store_loaded_plugins()
    }

    fn store_loaded_plugins(&mut self) -> Result<(), String> {
        let mut paths: Vec<String> = self
            .plugins
            .iter()
            .filter(|p| p.borrow().manifest.autoload && !p.borrow().dropin)
            .map(|p| p.borrow().path.display().to_string())
            .collect();
        // A file with several plugins is listed once.
        let mut seen = std::collections::BTreeSet::new();
        paths.retain(|p| seen.insert(p.clone()));
        let values = paths.into_iter().map(Value::Text).collect();
        self.settings
            .set_values(LOADED_SETTING, values)
            .map_err(|e| e.to_string())?;
        self.persist_settings(false)
    }

    /// The plugins listed for every start, then those in the drop-in folder (ECT-006),
    /// loaded and initialised (API-002). One that fails is left out with a system message;
    /// a listed one stays listed. A drop-in of a name already loaded is skipped.
    pub fn restore_plugins(&mut self) {
        let listed: Vec<PathBuf> = self
            .settings
            .values(LOADED_SETTING)
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_text().filter(|t| !t.is_empty()).map(PathBuf::from))
            .collect();
        let mut dropins: Vec<PathBuf> = std::fs::read_dir(self.dropins_dir())
            .map(|d| {
                d.filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "wasm"))
                    .collect()
            })
            .unwrap_or_default();
        dropins.sort();
        let all = listed
            .into_iter()
            .map(|p| (p, false))
            .chain(dropins.into_iter().map(|p| (p, true)));
        for (path, dropin) in all {
            let result = std::fs::read(&path)
                .map_err(|e| format!("{}: {e}", path.display()))
                .and_then(|bytes| Plugin::instantiate(&path, &bytes))
                .and_then(|plugins| {
                    for mut plugin in plugins {
                        let loaded = |p: &PluginRef| p.borrow().name() == plugin.name();
                        if dropin && self.plugins.iter().any(loaded) {
                            continue;
                        }
                        plugin.dropin = dropin;
                        self.check_plugin_methods(&plugin)?;
                        self.start_plugin(Rc::new(RefCell::new(plugin)))?;
                    }
                    Ok(())
                });
            if let Err(e) = result {
                self.log_message(modules::PLUGINS, 1, Severity::Warning, &e, None);
            }
        }
    }

    /// GUI initialisation (API-002): the main frame exists; only the desktop application
    /// calls this.
    pub fn init_plugins_gui(&mut self) {
        self.gui_started = true;
        for plugin in self.plugins.clone() {
            if let Err(e) = self.plugin_callback(&plugin, "seized_on_init_gui") {
                self.log_message(modules::PLUGINS, 3, Severity::Warning, &e, None);
            }
        }
    }

    /// The program closes (API-002): every plugin's exit callback.
    pub fn exit_plugins(&mut self) {
        for plugin in self.plugins.clone() {
            if let Err(e) = self.plugin_callback(&plugin, "seized_on_exit") {
                self.log_message(modules::PLUGINS, 3, Severity::Warning, &e, None);
            }
        }
    }

    /// Event `name` to the plugins that handle it.
    pub(crate) fn fire_plugin_event(&mut self, name: &str) {
        let handlers: Vec<PluginRef> = self
            .plugins
            .iter()
            .filter(|p| {
                p.try_borrow()
                    .is_ok_and(|p| p.manifest.events.iter().any(|e| e == name))
            })
            .cloned()
            .collect();
        for plugin in handlers {
            // The plugin whose call raised the event is not called again inside it.
            if plugin.try_borrow_mut().is_err() {
                continue;
            }
            let result = self
                .call_plugin(&plugin, "seized_event", |p| {
                    let (ptr, len) = p.write_in(name.as_bytes())?;
                    Ok(vec![Val::I32(ptr), Val::I32(len)])
                })
                .and_then(|v| match v {
                    None | Some(Val::I32(0)) => Ok(()),
                    Some(v) => Err(format!(
                        "{} failed on {name} ({v:?})",
                        plugin.borrow().name()
                    )),
                });
            if let Err(e) = result {
                self.log_message(modules::PLUGINS, 4, Severity::Warning, &e, None);
            }
        }
    }
}

/// Strings of plugin actions live as long as the program (as those of scripts, ADR-0093).
pub(crate) fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

/// Registers the actions `plugin` declares.
pub(crate) fn register_actions(
    registry: &mut seized_core::action::ActionRegistry<AppState>,
    plugin: &PluginRef,
) {
    let p = plugin.borrow();
    for a in &p.manifest.actions {
        let params: Vec<Param> = a
            .params
            .iter()
            .map(|d| {
                let values: &'static [&'static str] = Box::leak(
                    d.values
                        .iter()
                        .map(|v| leak(v))
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                );
                let param = if d.optional {
                    Param::optional(leak(&d.name), leak(&d.description), leak(&d.default))
                } else {
                    Param::required(leak(&d.name), leak(&d.description))
                };
                param.one_of(values)
            })
            .collect();
        let label = if a.label.is_empty() { &a.id } else { &a.label };
        let description = if a.description.is_empty() {
            format!("Declared by plugin {}", p.manifest.name)
        } else {
            a.description.clone()
        };
        let def = ActionDef::new(leak(&a.id), leak(label), leak(&description))
            .params(Box::leak(params.into_boxed_slice()));
        let (plugin, id) = (Rc::clone(plugin), a.id.clone());
        registry.register_overload(def, PRIORITY, move |s: &mut AppState, c| {
            s.run_plugin_action(&plugin, &id, c)
                .map_err(ActionError::Failed)
        });
    }
    crate::plugin_contributions::register_interactions(registry, plugin);
}

/// Removes the actions `plugin` declared.
pub(crate) fn unregister_actions(
    registry: &mut seized_core::action::ActionRegistry<AppState>,
    plugin: &PluginRef,
) {
    for a in &plugin.borrow().manifest.actions {
        registry.unregister(&a.id, PRIORITY);
    }
    for i in &plugin.borrow().manifest.interactions {
        registry.unregister(&i.id, PRIORITY);
    }
}

/// The add-in manager (API-004): each loaded plugin with its version, API version and
/// file, its menu items and Unload; Load… adds one. Returns whether it closes.
pub fn manager_ui(state: &mut AppState, ui: &mut eframe::egui::Ui, i: &crate::i18n::I18n) -> bool {
    use eframe::egui;
    if state.plugins.is_empty() {
        ui.weak(i.tr("No plug-in is loaded."));
    }
    let mut unload = None;
    let mut run = None;
    egui::Grid::new("plugins").striped(true).show(ui, |ui| {
        for h in [
            "Plug-in",
            "Version",
            "API",
            "Source",
            "Modules",
            "Menu items",
            "",
        ] {
            ui.strong(i.tr(h));
        }
        ui.end_row();
        for plugin in &state.plugins {
            let p = plugin.borrow();
            ui.label(p.name()).on_hover_text(format!(
                "{}\n{}",
                p.path.display(),
                p.manifest.description
            ));
            ui.label(&p.manifest.version);
            ui.label(p.api.to_string());
            // ECT-006: drop-ins load from their folder at every start, whatever Unload does.
            if p.dropin {
                ui.label(i.tr("Drop-in"))
                    .on_hover_text(i.tr("Loaded from the drop-in folder at every start"));
            } else {
                ui.label(i.tr("Loaded"));
            }
            // HLIB-073: the areas whose Plugins menu offers it.
            let modules: Vec<&str> = p
                .manifest
                .modules
                .iter()
                .map(|m| {
                    MODULES
                        .iter()
                        .find(|(k, _)| k == m)
                        .map_or(m.as_str(), |(_, l)| i.tr(l))
                })
                .collect();
            ui.label(modules.join(", "));
            ui.horizontal(|ui| {
                for item in &p.manifest.menu {
                    if ui.button(&item.label).clicked() {
                        run = Some(item.clone());
                    }
                }
            });
            if ui.button(i.tr("Unload")).clicked() {
                unload = Some(p.name().to_string());
            }
            ui.end_row();
        }
    });
    ui.separator();
    let addon_result = crate::addons::list_ui(state, ui, i);
    let mut load = false;
    let mut close = false;
    ui.separator();
    ui.horizontal(|ui| {
        load = ui
            .button(i.tr("Load…"))
            .on_hover_text(i.tr("Load a plug-in; it is loaded again at every start"))
            .clicked();
        close = ui.button(i.tr("Close")).clicked();
    });
    if let Some(item) = run {
        state.run_extension(&item.action);
    }
    let result = if let Err(e) = addon_result {
        Err(e)
    } else if let Some(name) = unload {
        state.unload_plugin(&name, false)
    } else if load
        && let Some(file) = state
            .picker
            .open_file(&state.projects_dir, crate::picker::FileKind::Plugin)
    {
        state.load_plugin(&file)
    } else {
        Ok(())
    };
    if let Err(e) = result {
        state.log_message(modules::PLUGINS, 5, Severity::Warning, &e, None);
        state.report_action_error(e);
    }
    close
}

impl AppState {
    /// The menu items the loaded plug-ins offer in area `module`'s Plugins menu (HLIB-073).
    pub fn plugin_menu(&self, module: &str) -> Vec<MenuItem> {
        self.plugins
            .iter()
            .filter(|p| p.borrow().manifest.modules.iter().any(|m| m == module))
            .flat_map(|p| p.borrow().manifest.menu.clone())
            .collect()
    }
}

/// An area's Plugins menu (HLIB-073): its plug-ins' menu items, each run when chosen.
pub fn module_menu(
    state: &mut AppState,
    ui: &mut eframe::egui::Ui,
    i: &crate::i18n::I18n,
    module: &str,
) {
    if let Some(item) = items_menu(ui, i, &state.plugin_menu(module)) {
        state.run_extension(&item.action);
    }
}

/// A Plugins menu of `items`, none without any; the item chosen, for the caller to run.
pub fn items_menu(
    ui: &mut eframe::egui::Ui,
    i: &crate::i18n::I18n,
    items: &[MenuItem],
) -> Option<MenuItem> {
    let mut run = None;
    if !items.is_empty() {
        ui.menu_button(i.tr("Plugins"), |ui| {
            for item in items {
                if ui.button(&item.label).clicked() {
                    run = Some(item.clone());
                    ui.close();
                }
            }
        });
    }
    run
}

/// RegisterModule (API-004, AUTO-055) and the add-in manager.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "plugin.manage",
            "Plug-ins…",
            "The loaded plug-ins: load, unload and run their menu items",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.dialog = Some(crate::state::Dialog::Plugins);
            Ok(())
        },
    );
    const REGISTER_MODULE: &[Param] = &[
        Param::optional(
            "register",
            "The plugin file to load; relative to the working folder",
            "",
        ),
        Param::optional(
            "unregister",
            "The plugin to unload, by name or file title",
            "",
        ),
        Param::optional(
            "unregisterInternal",
            "The plugin to unload even when its unregister callback fails",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "RegisterModule",
            "Register module",
            "Load or unload a plugin",
        )
        .params(REGISTER_MODULE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let given = |k: &str| c.get(k).filter(|v| !v.is_empty()).map(str::to_string);
            match (
                given("register"),
                given("unregister"),
                given("unregisterInternal"),
            ) {
                (Some(file), None, None) => {
                    let path = std::path::absolute(&file)
                        .map_err(|e| ActionError::Failed(e.to_string()))?;
                    s.load_plugin(&path)
                }
                (None, Some(name), None) => s.unload_plugin(&name, false),
                (None, None, Some(name)) => s.unload_plugin(&name, true),
                _ => {
                    return Err(ActionError::InvalidArgument(
                        "give one of register, unregister and unregisterInternal".into(),
                    ));
                }
            }
            .map_err(ActionError::Failed)
        },
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;

    /// `s` as a WAT string literal.
    fn wat_str(s: &str) -> String {
        s.replace('\\', "\\\\").replace('"', "\\\"")
    }

    fn packed(offset: u64, s: &str) -> u64 {
        (offset << 32) | s.len() as u64
    }

    /// A plugin written in WAT: API version `api`; `on_unregister` returns `unregister`.
    /// Its on_init sets the phone number, its GUI init the user code, its action
    /// PluginHello sets the e-mail through the SetSetting action and answers 42, PluginFail
    /// is refused, and its startup handler sets the customer number.
    pub(crate) fn sample_plugin(dir: &Path, api: i32, unregister: i32) -> PathBuf {
        let wasm = sample_wasm(SAMPLE_MANIFEST, api, unregister, "");
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join("Acme.SeizedPlugin.Hello.wasm");
        std::fs::write(&path, wasm).unwrap();
        path
    }

    const SAMPLE_MANIFEST: &str = r#"{"name":"Hello","version":"1.0","description":"A sample","actions":[{"id":"PluginHello","label":"Hello","params":[{"name":"who","optional":true}]},{"id":"PluginFail"}],"menu":[{"label":"Say hello","action":"PluginHello"}],"events":["startup"],"modules":["library"]}"#;

    /// The sample plugin of [`sample_plugin`] with manifest `manifest` and the import lines
    /// `imports` added, as a binary.
    fn sample_wasm(manifest: &str, api: i32, unregister: i32, imports: &str) -> Vec<u8> {
        let init = r#"{"set_setting":{"name":"user.identity.phone","value":"555"}}"#;
        let gui = r#"{"set_setting":{"name":"user.identity.code","value":"gui"}}"#;
        let exec = r#"{"execute":{"action":"SetSetting","params":{"set":"user.identity.email","value":"p@x.org"}}}"#;
        let event = r#"{"set_setting":{"name":"user.identity.customer_number","value":"started"}}"#;
        let ok = r#"{"params":{"answer":"42"}}"#;
        let refused = r#"{"error":"refused"}"#;
        let wat = format!(
            r#"(module
  (import "seized" "request" (func $request (param i32 i32) (result i32)))
  (import "seized" "take_reply" (func $take_reply (param i32)))
  {imports}
  (memory (export "memory") 1)
  (global $heap (mut i32) (i32.const 32768))
  (data (i32.const 0) "{m}")
  (data (i32.const 8192) "{i}")
  (data (i32.const 9216) "{g}")
  (data (i32.const 10240) "{x}")
  (data (i32.const 11264) "{e}")
  (data (i32.const 12288) "{ok}")
  (data (i32.const 13312) "{no}")
  (func (export "seized_alloc") (param $n i32) (result i32) (local $p i32)
    (local.set $p (global.get $heap))
    (global.set $heap (i32.add (global.get $heap) (local.get $n)))
    (local.get $p))
  (func (export "seized_api_version") (result i32) (i32.const {api}))
  (func (export "seized_manifest") (result i64) (i64.const {pm}))
  (func (export "seized_on_init") (result i32)
    (drop (call $request (i32.const 8192) (i32.const {li}))) (i32.const 0))
  (func (export "seized_on_init_gui") (result i32)
    (drop (call $request (i32.const 9216) (i32.const {lg}))) (i32.const 0))
  (func (export "seized_on_unregister") (result i32) (i32.const {unregister}))
  (func (export "seized_event") (param i32 i32) (result i32)
    (drop (call $request (i32.const 11264) (i32.const {le}))) (i32.const 0))
  (func (export "seized_action") (param i32 i32 i32 i32) (result i64)
    (if (result i64) (i32.eq (local.get 1) (i32.const 11))
      (then
        (drop (call $request (i32.const 10240) (i32.const {lx})))
        (call $take_reply (i32.const 20480))
        (i64.const {pok}))
      (else (i64.const {pno})))))"#,
            m = wat_str(manifest),
            i = wat_str(init),
            g = wat_str(gui),
            x = wat_str(exec),
            e = wat_str(event),
            ok = wat_str(ok),
            no = wat_str(refused),
            pm = packed(0, manifest),
            imports = imports,
            li = init.len(),
            lg = gui.len(),
            lx = exec.len(),
            le = event.len(),
            pok = packed(12288, ok),
            pno = packed(13312, refused),
        );
        wat::parse_str(&wat).expect("the sample plugin compiles")
    }

    /// The sample plugin with `manifest` written as `file` in `dir`.
    fn plugin_file(dir: &Path, file: &str, manifest: &str, imports: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join(file);
        std::fs::write(&path, sample_wasm(manifest, 1, 0, imports)).unwrap();
        path
    }

    /// A manifest registering `L.Increment.execute` with argument types `types` as the
    /// action PluginHello.
    fn method_manifest(types: &str) -> String {
        format!(
            r#"{{"name":"Methods","actions":[{{"id":"PluginHello"}}],"methods":[{{"type":"L.Increment","name":"execute","arguments":[{types}],"static":false,"action":"PluginHello"}}]}}"#
        )
    }

    /// A model with the command L.Increment whose native method `execute` takes
    /// `by: Integer`.
    fn native_model(s: &mut AppState, dir: &Path) {
        use seized_core::config_method as cmeth;
        s.settings
            .set(
                crate::config_workbench_ui::CONNECTION_SETTING,
                Value::Text(String::new()),
            )
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let lib = s
            .new_config_assembly(
                seized_core::config_model::AssemblyKind::Library,
                "L",
                &["Base".into()],
            )
            .unwrap();
        let doc = s.config_doc().unwrap();
        let (cmd, c) = cmeth::add_command(doc, lib, "Increment").unwrap();
        s.config_commit("command", vec![c]).unwrap();
        let doc = s.config_doc().unwrap();
        let (m, c) = cmeth::add_method(doc, cmd, cmeth::EXECUTE, cmeth::Language::Native).unwrap();
        s.config_commit("method", vec![c]).unwrap();
        let doc = s.config_doc().unwrap();
        let mut d = cmeth::MethodDraft::of(doc.get(m).unwrap());
        d.arguments = "by: Integer".into();
        let cs = cmeth::set_method(doc, m, &d).unwrap();
        s.config_commit("method", cs).unwrap();
        s.save_model().unwrap();
    }

    #[test]
    fn native_methods_are_checked_against_the_model_and_run() {
        // ECT-005 AC: a mismatched argument list is refused at load with a clear error; the
        // corrected registration loads and runs the method.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        native_model(&mut s, tmp.path());
        let dir = tmp.path().join("plugins");
        let wrong = plugin_file(
            &dir,
            "Acme.SeizedPlugin.Methods.wasm",
            &method_manifest(r#""String""#),
            "",
        );
        let e = s.load_plugin(&wrong).unwrap_err();
        assert!(
            e.contains("L.Increment.execute: the model declares the arguments (Integer), the plug-in registers (String)"),
            "{e}"
        );
        assert!(s.plugins.is_empty());
        let right = plugin_file(
            &dir,
            "Acme.SeizedPlugin.Methods.wasm",
            &method_manifest(r#""Integer""#),
            "",
        );
        s.load_plugin(&right).unwrap();
        s.run_config_command(
            "L.Increment",
            &[seized_core::config_component::Datum::Int(2)],
        )
        .unwrap();
        assert_eq!(
            setting(&s, "user.identity.email"),
            "p@x.org",
            "the plugin action ran"
        );
        // A model changed after loading: opening it reports the mismatch, and running fails
        // with it.
        let doc = s.config_doc().unwrap();
        let m = seized_core::config_method::command_named(doc, "L.Increment")
            .unwrap()
            .id;
        let m = seized_core::config_method::command_method(doc, m)
            .unwrap()
            .id;
        let mut d = seized_core::config_method::MethodDraft::of(doc.get(m).unwrap());
        d.arguments = "by: Real".into();
        let cs = seized_core::config_method::set_method(doc, m, &d).unwrap();
        s.config_commit("method", cs).unwrap();
        s.save_model().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        let w = s.config_workbench.as_ref().unwrap();
        assert!(
            w.log
                .actions
                .iter()
                .flat_map(|a| &a.children)
                .any(|e| e.text.contains("(Real), the plug-in registers (Integer)")),
            "reported when the model opens"
        );
        let e = s
            .run_config_command(
                "L.Increment",
                &[seized_core::config_component::Datum::Real(2.0)],
            )
            .unwrap_err();
        assert!(e.contains("(Real), the plug-in registers (Integer)"), "{e}");
        // A manifest naming an action it does not declare does not load at all.
        let bad = plugin_file(
            &dir,
            "Acme.SeizedPlugin.Bad.wasm",
            r#"{"name":"Bad","methods":[{"type":"L.Increment","name":"execute","action":"Nope"}]}"#,
            "",
        );
        assert!(
            s.load_plugin(&bad)
                .unwrap_err()
                .contains("does not declare")
        );
    }

    #[test]
    fn drop_ins_load_at_every_start_and_are_listed() {
        // ECT-006 AC: a plugin exported into the drop-in folder is listed after a restart.
        let tmp = tempfile::tempdir().unwrap();
        let s = test_state(tmp.path());
        sample_plugin(&s.dropins_dir(), 1, 0);
        let mut again = test_state(tmp.path());
        again.restore_plugins();
        assert_eq!(again.plugins.len(), 1);
        let p = again.plugins[0].borrow();
        assert_eq!(p.name(), "Hello");
        assert!(p.dropin);
        drop(p);
        assert!(again.actions.get("PluginHello").is_some());
        // Not written to the list of loaded plugins: the folder brings it back.
        again.store_loaded_plugins().unwrap();
        assert!(
            again
                .settings
                .values(LOADED_SETTING)
                .unwrap_or_default()
                .iter()
                .all(|v| v.as_text().is_none_or(str::is_empty))
        );
        // The same plugin loaded from the list as well is not loaded twice.
        let listed = sample_plugin(&tmp.path().join("listed"), 1, 0);
        let mut s = test_state(tmp.path());
        s.load_plugin(&listed).unwrap();
        let mut third = test_state(tmp.path());
        third.restore_plugins();
        assert_eq!(third.plugins.len(), 1);
        assert!(!third.plugins[0].borrow().dropin);
    }

    #[test]
    fn the_conformance_checklist() {
        // ECT-004 AC: a conforming plugin passes; a plugin needing an execution environment
        // (a WASI import), a badly named one and a method plugin with UI contributions fail.
        let tmp = tempfile::tempdir().unwrap();
        let failed = |checks: &[Check]| -> Vec<&'static str> {
            checks
                .iter()
                .filter(|c| c.problem.is_some())
                .map(|c| c.item)
                .collect()
        };
        let good = sample_plugin(tmp.path(), 1, 0);
        let checks = check_plugin_file(&good);
        assert!(failed(&checks).is_empty(), "{checks:?}");
        assert!(checks.len() >= 6);
        let wasi = plugin_file(
            tmp.path(),
            "Acme.SeizedPlugin.Wasi.wasm",
            SAMPLE_MANIFEST,
            r#"(import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))"#,
        );
        let checks = check_plugin_file(&wasi);
        assert_eq!(failed(&checks), ["Imports"]);
        let text = checks.iter().find_map(|c| c.problem.clone()).unwrap();
        assert!(text.contains("wasi_snapshot_preview1.fd_write"), "{text}");
        let named = plugin_file(tmp.path(), "hello.wasm", SAMPLE_MANIFEST, "");
        assert_eq!(failed(&check_plugin_file(&named)), ["File name"]);
        let ui = plugin_file(
            tmp.path(),
            "com.acme.SeizedPlugin.Ui.wasm",
            r#"{"name":"Ui","actions":[{"id":"PluginHello"}],"menu":[{"label":"x","action":"PluginHello"}],"methods":[{"type":"L.Increment","name":"execute","action":"PluginHello"}]}"#,
            "",
        );
        assert_eq!(failed(&check_plugin_file(&ui)), ["Native methods"]);
        assert!(conventional_name("com.acme.SeizedPlugin.Tools"));
        assert!(!conventional_name("SeizedPlugin.Tools"));
        assert!(!conventional_name("Acme.SeizedPlugin"));
    }

    fn setting(s: &AppState, path: &str) -> String {
        s.settings.text(path).to_string()
    }

    #[test]
    fn a_plugin_loads_initialises_and_offers_its_actions() {
        // API-002, API-004: loaded, initialised without GUI, its actions run through the
        // host requests and its results come back.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = sample_plugin(&tmp.path().join("plugins"), 1, 0);
        let mut c = ActionContext::from([("register", file.to_str().unwrap())]);
        s.run_action(Some(Channel::CommandLine), "RegisterModule", &mut c)
            .unwrap();
        assert_eq!(setting(&s, "user.identity.phone"), "555", "on_init ran");
        assert_eq!(setting(&s, "user.identity.code"), "", "no GUI: no GUI init");
        let mut c = ActionContext::from([("who", "you")]);
        s.run_action(Some(Channel::CommandLine), "PluginHello", &mut c)
            .unwrap();
        assert_eq!(c.get("answer"), Some("42"));
        assert_eq!(setting(&s, "user.identity.email"), "p@x.org");
        let err = s
            .run_action(
                Some(Channel::Script),
                "PluginFail",
                &mut ActionContext::new(),
            )
            .unwrap_err();
        assert!(err.to_string().contains("refused"), "{err}");
        // A menu item, run as its action (T6.34 acceptance).
        let item = s.plugins[0].borrow().manifest.menu[0].clone();
        assert_eq!(item.label, "Say hello");
        s.run_extension(&item.action);
        s.fire_event(crate::scripting::STARTUP);
        assert_eq!(setting(&s, "user.identity.customer_number"), "started");
        s.init_plugins_gui();
        assert_eq!(setting(&s, "user.identity.code"), "gui");
        // Listed for the next start, and loaded again there.
        let mut again = test_state(tmp.path());
        again.restore_plugins();
        assert_eq!(again.plugins.len(), 1);
        assert!(again.actions.get("PluginHello").is_some());
        // Unloaded: the action no longer resolves (API-004 acceptance).
        let mut c = ActionContext::from([("unregister", "Acme.SeizedPlugin.Hello")]);
        s.run_action(Some(Channel::CommandLine), "RegisterModule", &mut c)
            .unwrap();
        assert!(s.actions.get("PluginHello").is_none());
        assert!(
            s.settings
                .values(LOADED_SETTING)
                .unwrap_or_default()
                .iter()
                .all(|v| v.as_text().is_none_or(str::is_empty))
        );
    }

    #[test]
    fn a_plugin_targets_its_modules_and_never_loads_from_a_network_share() {
        // HLIB-073 AC: a plug-in file on a network share is refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        for share in [
            "//server/plugins/x.wasm",
            "\\\\server\\plugins\\x.wasm",
            "smb://server/x.wasm",
        ] {
            let err = s.load_plugin(Path::new(share)).unwrap_err();
            assert!(err.contains("network share"), "{err}");
        }
        // A mapped drive is a share too; the innermost mount decides.
        #[cfg(not(windows))]
        {
            let mounts = "/dev/sda1 / ext4 rw 0 0\n\
                          //nas/data /mnt/my\\040nas cifs rw 0 0\n\
                          tmpfs /mnt/my\\040nas/local tmpfs rw 0 0\n";
            assert!(network_mount(mounts, Path::new("/mnt/my nas/x.wasm")));
            assert!(!network_mount(
                mounts,
                Path::new("/mnt/my nas/local/x.wasm")
            ));
            assert!(!network_mount(mounts, Path::new("/home/x.wasm")));
        }
        let path = sample_plugin(&tmp.path().join("p"), PLUGIN_API_VERSION, 0);
        s.load_plugin(&path).unwrap();
        let library = s.plugin_menu("library");
        assert_eq!(library.len(), 1);
        assert_eq!(library[0].label, "Say hello");
        assert!(s.plugin_menu("workspace").is_empty());
    }

    #[test]
    fn one_file_holds_several_plugins() {
        // HLIB-073: each with its own name, modules and menu; the file is listed once.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let one = |name: &str, module: &str, action: &str| {
            format!(
                r#"{{"name":"{name}","version":"1.0","description":"","actions":[{{"id":"{action}"}}],"menu":[{{"label":"{name}","action":"{action}"}}],"events":[],"modules":["{module}"]}}"#
            )
        };
        let manifest = format!(
            "[{},{}]",
            one("First", "library", "PluginFirst"),
            one("Second", "nailboard", "PluginSecond")
        );
        let path = tmp.path().join("Acme.SeizedPlugin.Two.wasm");
        std::fs::write(&path, sample_wasm(&manifest, PLUGIN_API_VERSION, 0, "")).unwrap();
        s.load_plugin(&path).unwrap();
        assert_eq!(s.plugins.len(), 2);
        assert_eq!(s.plugin_menu("library")[0].label, "First");
        assert_eq!(s.plugin_menu("nailboard")[0].label, "Second");
        assert_eq!(s.settings.values(LOADED_SETTING).unwrap().len(), 1);
        s.unload_plugin("First", false).unwrap();
        assert_eq!(s.plugins.len(), 1);
    }

    #[test]
    fn a_plugin_needing_a_newer_api_is_refused_with_both_versions() {
        // T6.34 acceptance (SYS-005).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = sample_plugin(tmp.path(), PLUGIN_API_VERSION + 1, 0);
        let err = s.load_plugin(&file).unwrap_err();
        let needs = format!("needs API version {}", PLUGIN_API_VERSION + 1);
        assert!(err.contains(&needs), "{err}");
        let offers = format!("offers {PLUGIN_API_VERSION}");
        assert!(err.contains(&offers), "{err}");
        assert!(s.plugins.is_empty());
        assert_eq!(setting(&s, "user.identity.phone"), "", "none of it ran");
    }

    #[test]
    fn a_failing_unregister_keeps_the_plugin_unless_internal() {
        // API-004: unregisterInternal removes it all the same.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = sample_plugin(tmp.path(), 1, 1);
        s.load_plugin(&file).unwrap();
        assert!(s.load_plugin(&file).is_err(), "loaded twice");
        assert!(s.unload_plugin("Hello", false).is_err());
        assert!(s.actions.get("PluginHello").is_some());
        s.unload_plugin("Hello", true).unwrap();
        assert!(s.plugins.is_empty() && s.actions.get("PluginHello").is_none());
    }

    /// The template plugin built by the Rust compiler from the SDK passes the checklist,
    /// loads, and runs as an action and as the native method it registers (API-003,
    /// ECT-003 to ECT-006). It needs the wasm32 target: CI's plugin SDK step builds
    /// `plugins/template` (`cargo build --release --target wasm32-unknown-unknown`) and runs
    /// this with `--ignored`.
    #[test]
    #[ignore = "needs plugins/template built for wasm32-unknown-unknown"]
    fn the_template_plugin_built_by_the_compiler_runs() {
        use seized_core::config_method as cmeth;
        let built = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../plugins/template/target/wasm32-unknown-unknown/release/acme_seizedplugin_template.wasm",
        );
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        // ECT-006: exported into the drop-in folder under its conventional name.
        std::fs::create_dir_all(s.dropins_dir()).unwrap();
        let file = s.dropins_dir().join("Acme.SeizedPlugin.Template.wasm");
        std::fs::copy(&built, &file).unwrap();
        let failed: Vec<Check> = check_plugin_file(&file)
            .into_iter()
            .filter(|c| c.problem.is_some())
            .collect();
        assert!(failed.is_empty(), "{failed:?}");
        // The model declares Acme.Tools.Greet.execute(who: String), native.
        s.settings
            .set(
                crate::config_workbench_ui::CONNECTION_SETTING,
                Value::Text(String::new()),
            )
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        let lib = s
            .new_config_assembly(
                seized_core::config_model::AssemblyKind::Library,
                "Acme",
                &["Base".into()],
            )
            .unwrap();
        let unit = s.new_config_unit(lib, "Tools", "").unwrap();
        let doc = s.config_doc().unwrap();
        let (cmd, c) = cmeth::add_command(doc, unit, "Greet").unwrap();
        s.config_commit("command", vec![c]).unwrap();
        let doc = s.config_doc().unwrap();
        let (m, c) = cmeth::add_method(doc, cmd, cmeth::EXECUTE, cmeth::Language::Native).unwrap();
        s.config_commit("method", vec![c]).unwrap();
        let doc = s.config_doc().unwrap();
        let mut d = cmeth::MethodDraft::of(doc.get(m).unwrap());
        d.arguments = "who: String".into();
        let cs = cmeth::set_method(doc, m, &d).unwrap();
        s.config_commit("method", cs).unwrap();
        s.save_model().unwrap();
        // Restarted: the drop-in is loaded and listed, and its method checked.
        s.restore_plugins();
        assert_eq!(s.plugins.len(), 1);
        assert!(s.plugins[0].borrow().dropin);
        let mut c = ActionContext::from([("who", "Anna")]);
        s.run_action(Some(Channel::Script), "TemplateHello", &mut c)
            .unwrap();
        assert_eq!(c.get("greeting"), Some("Hello, Anna!"));
        let r = s.run_config_method(
            m,
            cmd,
            &[cmd],
            vec![seized_core::config_component::Datum::Str("Ben".into())],
        );
        assert_eq!(
            r,
            Ok(seized_core::config_component::Datum::Null),
            "the native method ran"
        );
    }

    #[test]
    fn lengths_and_growth_are_held_against_the_plugins_memory() {
        // A plugin naming 4 GB it does not have, in its manifest or in a request, is refused
        // before the program allocates them, and its memory grows to the limit only.
        let load = |manifest: u64, body: &str| {
            let text = r#"{"name":"Greedy","actions":[{"id":"Go"}]}"#;
            let manifest = if manifest == 0 {
                text.len() as u64
            } else {
                manifest
            };
            let wat = format!(
                r#"(module
  (import "seized" "request" (func $request (param i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{}")
  (data (i32.const 1024) "{}")
  (func (export "seized_api_version") (result i32) (i32.const 1))
  (func (export "seized_manifest") (result i64) (i64.const {manifest}))
  (func (export "seized_on_init") (result i32) {body}))"#,
                wat_str(text),
                wat_str(r#"{"params":{}}"#),
            );
            Plugin::instantiate(Path::new("greedy.wasm"), &wat::parse_str(&wat).unwrap())
                .map(|mut p| p.remove(0))
        };
        let e = load(0xffff_ffff, "(i32.const 0)").unwrap_err();
        assert!(e.contains(OUTSIDE), "{e}");
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let mut init = |body: &str| {
            let p = Rc::new(RefCell::new(load(0, body).unwrap()));
            s.plugin_callback(&p, "seized_on_init")
        };
        let e = init("(call $request (i32.const 0) (i32.const -1))").unwrap_err();
        assert!(e.contains(OUTSIDE), "{e}");
        // memory.grow answers -1 beyond the limit (4096 pages), else the former size.
        init("(i32.add (memory.grow (i32.const 8192)) (i32.const 1))").unwrap();
        init("(i32.sub (memory.grow (i32.const 1024)) (i32.const 1))").unwrap();
    }

    /// A plugin with `manifest` whose actions answer with fixed results, told apart by the
    /// length of their ids.
    pub(crate) fn answering_plugin(
        dir: &Path,
        manifest: &str,
        answers: &[(&str, &str)],
    ) -> PathBuf {
        let mut data = String::new();
        let mut body = "(i64.const 0)".to_string();
        for (k, (id, answer)) in answers.iter().enumerate() {
            let at = 8192 + 1024 * k;
            data += &format!("(data (i32.const {at}) \"{}\")\n", wat_str(answer));
            body = format!(
                "(if (result i64) (i32.eq (local.get 1) (i32.const {})) (then (i64.const {})) (else {body}))",
                id.len(),
                packed(at as u64, answer),
            );
        }
        let wat = format!(
            r#"(module
  (memory (export "memory") 2)
  (global $heap (mut i32) (i32.const 32768))
  (data (i32.const 0) "{}")
  {data}
  (func (export "seized_alloc") (param $n i32) (result i32)
    (global.set $heap (i32.add (global.get $heap) (local.get $n)))
    (i32.sub (global.get $heap) (local.get $n)))
  (func (export "seized_api_version") (result i32) (i32.const 2))
  (func (export "seized_manifest") (result i64) (i64.const {}))
  (func (export "seized_action") (param i32 i32 i32 i32) (result i64) {body}))"#,
            wat_str(manifest),
            packed(0, manifest),
        );
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join("Acme.SeizedPlugin.Answers.wasm");
        std::fs::write(&path, wat::parse_str(&wat).unwrap()).unwrap();
        path
    }
}
