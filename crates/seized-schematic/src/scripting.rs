//! Scripts (ADR-0093; AUTO-010…016, API-014, API-015): Rhai source files whose functions
//! carry doc-comment tags (`/// @start`, `/// @action Name`, …), compiled against a
//! whitelist of modules and run on a worker thread that asks the main thread for every
//! action, setting and selection it needs.

use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

use rhai::module_resolvers::StaticModuleResolver;
use rhai::{AST, CallFnOptions, Dynamic, Engine, EvalAltResult, INT, Map, Module, Scope};
use seized_core::action::ActionContext;
use seized_core::value::Value;
use seized_store::system_log::{Severity, modules};

use crate::host_api::{Reply, Request};
use crate::state::AppState;

/// The modules a script may import (AUTO-010): the host's API. Rhai's standard packages
/// are always there and need no import.
pub const MODULES: &[&str] = &["seized"];

/// Operations a script may take before it is stopped: long enough for real work, short
/// enough that an endless loop ends.
const MAX_OPERATIONS: u64 = 500_000_000;

/// The role a tag gives a script function (AUTO-014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tag {
    Start,
    Action(String),
    Menu(String),
    Event(String),
    Register,
    Unregister,
}

impl Tag {
    /// The tag of one doc-comment line (`/// @action Name`), if it is one.
    fn parse(line: &str) -> Result<Option<Tag>, String> {
        let text = line.trim_start_matches('/').trim();
        let Some(tag) = text.strip_prefix('@') else {
            return Ok(None);
        };
        let (word, arg) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let arg = arg.trim().trim_matches('"').to_string();
        let needs = |t: fn(String) -> Tag| {
            if arg.is_empty() {
                Err(format!("@{word} needs a name"))
            } else {
                Ok(Some(t(arg.clone())))
            }
        };
        match word.to_ascii_lowercase().as_str() {
            "start" => Ok(Some(Tag::Start)),
            "action" => needs(Tag::Action),
            "menu" => needs(Tag::Menu),
            "event" => needs(Tag::Event),
            "register" => Ok(Some(Tag::Register)),
            "unregister" => Ok(Some(Tag::Unregister)),
            _ => Err(format!("unknown tag @{word}")),
        }
    }
}

/// A function of a script with its tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub params: Vec<String>,
    pub tags: Vec<Tag>,
}

/// A compiled script.
#[derive(Debug, Clone)]
pub struct Script {
    pub path: PathBuf,
    /// The file name without extension, which names the script for registration.
    pub name: String,
    pub functions: Vec<Function>,
    ast: Arc<AST>,
}

impl Script {
    /// Reads and compiles `path`. An import of a module outside [`MODULES`] fails here,
    /// before anything runs (AUTO-010).
    pub fn load(path: &Path) -> Result<Self, String> {
        let source =
            std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::compile(path, &source)
    }

    pub fn compile(path: &Path, source: &str) -> Result<Self, String> {
        let engine = engine(None);
        let ast = engine
            .compile_into_self_contained(&Scope::new(), source)
            .map_err(|e| format!("{}: {}", path.display(), describe(&e)))?;
        let functions = ast
            .iter_functions()
            .map(|f| {
                let tags = f
                    .comments
                    .iter()
                    .flat_map(|c| c.lines())
                    .filter_map(|l| Tag::parse(l).transpose())
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("{}: {}: {e}", path.display(), f.name))?;
                Ok(Function {
                    name: f.name.to_string(),
                    params: f.params.iter().map(|p| p.to_string()).collect(),
                    tags,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self {
            path: path.to_path_buf(),
            name: path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            functions,
            ast: Arc::new(ast),
        })
    }

    /// The functions carrying `tag`.
    pub fn tagged(&self, tag: &Tag) -> impl Iterator<Item = &Function> {
        self.functions.iter().filter(move |f| f.tags.contains(tag))
    }

    /// The one start function (AUTO-011).
    pub fn start(&self) -> Result<&Function, String> {
        let mut starts = self.tagged(&Tag::Start);
        match (starts.next(), starts.next()) {
            (Some(f), None) => Ok(f),
            (None, _) => Err(format!("{} has no @start function", self.name)),
            (Some(_), Some(_)) => Err(format!("{} has more than one @start function", self.name)),
        }
    }
}

/// A compile error with the module named, for the import case the spec asks about.
fn describe(e: &EvalAltResult) -> String {
    match e {
        EvalAltResult::ErrorModuleNotFound(name, _) => format!(
            "the module '{name}' is not available to scripts (available: {})",
            MODULES.join(", ")
        ),
        other => other.to_string(),
    }
}

/// The script's end of the channel to the main thread.
#[derive(Clone)]
pub(crate) struct Host(pub(crate) mpsc::Sender<(Request, mpsc::Sender<Reply>)>);

impl Host {
    pub(crate) fn ask(&self, request: Request) -> Result<Reply, Box<EvalAltResult>> {
        let (tx, rx) = mpsc::channel();
        self.0
            .send((request, tx))
            .map_err(|_| "the application is not listening")?;
        rx.recv()
            .map_err(|_| "the application did not answer".into())
    }
}

/// The engine scripts run in: Rhai's standard packages, the host API as global functions
/// and as module `seized`, and no other module. Without a host (compiling) the API fails
/// when called.
pub(crate) fn engine(host: Option<Host>) -> Engine {
    let mut engine = Engine::new();
    engine.set_max_operations(MAX_OPERATIONS);
    let api = api(host.clone());
    let mut resolver = StaticModuleResolver::new();
    resolver.insert(MODULES[0], api.clone());
    engine.set_module_resolver(resolver);
    engine.register_global_module(api.into());
    if let Some(h) = host {
        engine.on_print(move |text| {
            let _ = h.ask(Request::Message(Severity::Note, text.to_string()));
        });
    }
    engine
}

pub(crate) type Fallible<T> = Result<T, Box<EvalAltResult>>;

/// The script API (ADR-0093).
fn api(host: Option<Host>) -> Module {
    let mut m = Module::new();
    let h = move || -> Fallible<Host> {
        host.clone()
            .ok_or_else(|| "the script API is only available while a script runs".into())
    };

    // AUTO-012: actions through a calling context; the context after the call comes back.
    let hx = h.clone();
    let execute = move |name: &str, params: Map| -> Fallible<Map> {
        let mut c = ActionContext::new();
        for (k, v) in params {
            c.set(&k, v.to_string());
        }
        match hx()?.ask(Request::Execute(name.to_string(), c))? {
            Reply::Context(Ok(c)) => Ok(c
                .params()
                .map(|(k, v)| (k.into(), Dynamic::from(v.to_string())))
                .collect()),
            Reply::Context(Err(e)) => Err(format!("{name}: {e}").into()),
            _ => Err("unexpected answer".into()),
        }
    };
    let ex = execute.clone();
    m.set_native_fn("execute", move |name: &str| ex(name, Map::new()));
    m.set_native_fn("execute", execute);

    // ECS-032: the natural order of texts (text2 before text10), as formulas sort them.
    m.set_native_fn(
        "natural_compare",
        |a: &str, b: &str| -> Fallible<rhai::INT> {
            Ok(match seized_core::config_formula::natural_cmp(a, b) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            })
        },
    );
    m.set_native_fn(
        "sort_natural",
        |list: rhai::Array| -> Fallible<rhai::Array> {
            let mut texts: Vec<String> = list
                .into_iter()
                .map(|d| {
                    d.into_string()
                        .map_err(|t| format!("sort_natural sorts texts, not {t}"))
                })
                .collect::<Result<_, _>>()?;
            texts.sort_by(|a, b| seized_core::config_formula::natural_cmp(a, b));
            Ok(texts.into_iter().map(Dynamic::from).collect())
        },
    );

    // AUTO-013: settings by name and index.
    let hg = h.clone();
    let get = move |name: &str, index: INT| -> Fallible<Value> {
        let index = usize::try_from(index).map_err(|_| "a negative index")?;
        match hg()?.ask(Request::GetSetting(name.to_string(), index))? {
            Reply::Setting(r) => r.map_err(Into::into),
            _ => Err("unexpected answer".into()),
        }
    };
    let hs = h.clone();
    let set = move |name: &str, index: INT, value: Value| -> Fallible<()> {
        let index = usize::try_from(index).map_err(|_| "a negative index")?;
        match hs()?.ask(Request::SetSetting(name.to_string(), index, value))? {
            Reply::Done(r) => r.map_err(Into::into),
            _ => Err("unexpected answer".into()),
        }
    };
    macro_rules! typed {
        ($get:literal, $set:literal, $ty:ty, $from:expr, $to:expr) => {{
            let g = get.clone();
            let read = move |name: &str, index: INT| -> Fallible<$ty> {
                let v = g(name, index)?;
                ($from)(&v).ok_or_else(|| format!("setting '{name}' is no {}", $get).into())
            };
            let r = read.clone();
            m.set_native_fn($get, move |name: &str| r(name, 0));
            m.set_native_fn($get, read);
            let s = set.clone();
            let write = move |name: &str, value: $ty, index: INT| s(name, index, ($to)(value));
            let w = write.clone();
            m.set_native_fn($set, move |name: &str, value: $ty| w(name, value, 0));
            m.set_native_fn($set, write);
        }};
    }
    typed!("get_bool", "set_bool", bool, Value::as_bool, Value::Bool);
    typed!("get_int", "set_int", INT, Value::as_int, Value::Int);
    typed!("get_double", "set_double", f64, Value::as_dec, Value::Dec);
    typed!(
        "get_string",
        "set_string",
        rhai::ImmutableString,
        |v: &Value| v.as_text().map(Into::into),
        |v: rhai::ImmutableString| Value::Text(v.to_string())
    );

    // API-023: the selection set, objects by id.
    let hsel = h.clone();
    m.set_native_fn("selection", move || -> Fallible<Map> {
        let Reply::Selection(set) = hsel()?.ask(Request::Selection)? else {
            return Err("unexpected answer".into());
        };
        let ids = |v: &[seized_core::object::ObjectId]| -> rhai::Array {
            v.iter().map(|id| Dynamic::from(id.to_string())).collect()
        };
        let mut out = Map::new();
        out.insert(
            "project".into(),
            Dynamic::from(
                set.project
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
            ),
        );
        out.insert("pages".into(), Dynamic::from(ids(&set.pages)));
        out.insert("objects".into(), Dynamic::from(ids(&set.objects)));
        Ok(out)
    });

    // API-027: a scheme group's schemes and the one in use.
    let hs = h.clone();
    let schemes = move |group: &str| -> Fallible<(Vec<String>, Option<String>)> {
        match hs()?.ask(Request::Schemes(group.to_string()))? {
            Reply::Schemes(r) => r.map_err(Into::into),
            _ => Err("unexpected answer".into()),
        }
    };
    let of = schemes.clone();
    m.set_native_fn("schemes", move |group: &str| -> Fallible<rhai::Array> {
        Ok(of(group)?.0.into_iter().map(Dynamic::from).collect())
    });
    m.set_native_fn("active_scheme", move |group: &str| -> Fallible<String> {
        Ok(schemes(group)?.1.unwrap_or_default())
    });

    let hm = h;
    m.set_native_fn("message", move |text: &str| -> Fallible<()> {
        hm()?
            .ask(Request::Message(Severity::Note, text.to_string()))
            .map(|_| ())
    });
    m
}

/// What a script function is called with.
pub enum Args {
    /// Strings bound in order to the function's parameters (AUTO-011).
    Strings(Vec<String>),
    /// The whole calling context, for a function taking the one parameter `context`.
    Context(ActionContext),
    /// Values bound in order to the function's parameters (ECA-040: matched by name before).
    Values(Vec<Dynamic>),
}

impl Args {
    /// The arguments for `f` from a calling context: `Param1` … `ParamN` in order, or the
    /// context itself when `f` takes `context` (API-015).
    pub fn for_function(f: &Function, c: &ActionContext) -> Self {
        if f.params == ["context"] {
            return Args::Context(c.clone());
        }
        Args::Strings(
            (1..)
                .map_while(|n| c.get(&format!("Param{n}")).map(str::to_string))
                .collect(),
        )
    }
}

impl AppState {
    /// Calls function `f` of `script` (ADR-0093): its top-level statements run first, then
    /// the function, on a worker thread this thread serves until it ends. A function taking
    /// `context` returns its results as a map, which goes into `context`.
    pub fn call_script(
        &mut self,
        script: &Script,
        f: &Function,
        args: Args,
        context: &mut ActionContext,
    ) -> Result<(), String> {
        let values: Vec<Dynamic> = match &args {
            Args::Strings(s) => {
                if s.len() < f.params.len() {
                    return Err(format!(
                        "{}::{} needs {} parameter(s), {} given",
                        script.name,
                        f.name,
                        f.params.len(),
                        s.len()
                    ));
                }
                s.iter()
                    .take(f.params.len())
                    .map(|v| Dynamic::from(v.clone()))
                    .collect()
            }
            Args::Context(c) => {
                let map: Map = c
                    .params()
                    .map(|(k, v)| (k.into(), Dynamic::from(v.to_string())))
                    .collect();
                vec![Dynamic::from(map)]
            }
            Args::Values(v) => v.clone(),
        };
        let ast = Arc::clone(&script.ast);
        let name = f.name.clone();
        let (tx, rx) = mpsc::channel::<(Request, mpsc::Sender<Reply>)>();
        let worker = std::thread::spawn(move || {
            let engine = engine(Some(Host(tx)));
            engine
                .call_fn_with_options::<Dynamic>(
                    CallFnOptions::new().eval_ast(true),
                    &mut Scope::new(),
                    &ast,
                    &name,
                    values,
                )
                .map_err(|e| e.to_string())
        });
        // The worker's sender goes when it ends, which ends this loop.
        for (request, reply) in rx {
            let answer = self.serve_request(modules::SCRIPTS, request);
            let _ = reply.send(answer);
        }
        let result = worker
            .join()
            .map_err(|_| format!("{} stopped unexpectedly", script.name))?
            .map_err(|e| format!("{}: {e}", script.name))?;
        if let Some(map) = result.try_cast::<Map>() {
            for (k, v) in map {
                context.set(&k, v.to_string());
            }
        }
        Ok(())
    }

    /// ECA-040: script `path`'s start function run after a generation, its parameters
    /// filled from `args` by name: whole numbers as Integers, the rest as text. `refreshFS`
    /// is the configurator's own and passed to no parameter. Returns what the script returns
    /// as a map.
    pub fn run_hook_script(
        &mut self,
        path: &Path,
        args: &[(String, String)],
    ) -> Result<ActionContext, String> {
        let script = Script::load(path)?;
        let f = script.start()?.clone();
        let values = f
            .params
            .iter()
            .map(|p| {
                let v = args
                    .iter()
                    .find(|(k, _)| k == p)
                    .map(|(_, v)| v.trim())
                    .ok_or_else(|| format!("{}: no argument {p}", script.name))?;
                Ok(match v.parse::<i64>() {
                    Ok(i) => Dynamic::from(i),
                    Err(_) => Dynamic::from(v.to_string()),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let mut context = ActionContext::default();
        self.call_script(&script, &f, Args::Values(values), &mut context)?;
        Ok(context)
    }

    /// Value `index` of setting `path` set and stored (ADR-0100).
    pub(crate) fn set_setting_at(
        &mut self,
        path: &str,
        index: usize,
        value: Value,
    ) -> Result<(), String> {
        if index == 0 {
            return self.set_setting(path, value);
        }
        self.settings
            .set_at(path, index, value)
            .map_err(|e| e.to_string())?;
        self.persist_settings(path.starts_with("project."))?;
        self.apply_settings();
        Ok(())
    }

    /// ExecuteScript (AUTO-011, API-015): runs the start function of `/ScriptFile` with
    /// the further parameters. Failures go to the system messages.
    pub fn execute_script(&mut self, c: &mut ActionContext) -> Result<(), String> {
        let file = c
            .get("ScriptFile")
            .ok_or("ScriptFile is needed")?
            .to_string();
        let result = Script::load(Path::new(&file)).and_then(|script| {
            let start = script.start()?.clone();
            let args = Args::for_function(&start, c);
            self.call_script(&script, &start, args, c)
        });
        if let Err(e) = &result {
            self.log_message(modules::SCRIPTS, 2, Severity::Warning, e, None);
        }
        result
    }
}

/// Overload priority of the actions scripts declare: above the built-in ones, so a script
/// may replace one until it is unloaded (ADR-0092).
pub const PRIORITY: i32 = 100;

/// The program's events scripts and plugins handle (AUTO-014, API-002): the program
/// started or closes, a project was opened or closes, a page was opened.
pub const STARTUP: &str = "startup";
pub const SHUTDOWN: &str = "shutdown";
pub const PROJECT_OPENED: &str = "project_opened";
pub const PROJECT_CLOSING: &str = "project_closing";
pub const PAGE_OPENED: &str = "page_opened";
pub const EVENTS: [&str; 5] = [
    STARTUP,
    SHUTDOWN,
    PROJECT_OPENED,
    PROJECT_CLOSING,
    PAGE_OPENED,
];

/// The indexed user setting listing the loaded script files.
pub const LOADED_SETTING: &str = "user.scripts.loaded";

/// A change of the action registry a script asks for, applied when no action runs.
pub enum RegistryChange {
    Add(Arc<Script>),
    Remove(Arc<Script>),
    AddPlugin(crate::plugins::PluginRef),
    RemovePlugin(crate::plugins::PluginRef),
}

/// The names of the actions `script` declares.
fn declared_actions(script: &Script) -> impl Iterator<Item = (&Function, &str)> {
    script.functions.iter().flat_map(|f| {
        f.tags.iter().filter_map(move |t| match t {
            Tag::Action(name) => Some((f, name.as_str())),
            _ => None,
        })
    })
}

/// The menu items of `script` (AUTO-014), each with the id of the action running it.
pub(crate) fn menu_items(script: &Script) -> impl Iterator<Item = (&Function, &str, String)> {
    script.functions.iter().flat_map(move |f| {
        f.tags.iter().filter_map(move |t| match t {
            Tag::Menu(text) => Some((f, text.as_str(), format!("{}.{}", script.name, f.name))),
            _ => None,
        })
    })
}

/// Strings of run-time actions live as long as the program (ADR-0093).
fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

impl AppState {
    /// Applies the queued registry changes, unless an action is still running.
    pub(crate) fn apply_registry_changes(&mut self) {
        if self.registry_changes.is_empty() {
            return;
        }
        let changes = std::mem::take(&mut self.registry_changes);
        let Some(registry) = std::rc::Rc::get_mut(&mut self.actions) else {
            self.registry_changes = changes;
            return;
        };
        for change in changes {
            match change {
                RegistryChange::Add(script) => {
                    let declared = declared_actions(&script)
                        .map(|(f, name)| (f, name.to_string(), name.to_string()));
                    let menu = menu_items(&script).map(|(f, text, id)| (f, id, text.to_string()));
                    for (f, id, label) in declared.chain(menu) {
                        let def = seized_core::action::ActionDef::new(
                            leak(id),
                            leak(label),
                            leak(format!("Declared by script {}", script.name)),
                        );
                        let (script, function) = (Arc::clone(&script), f.name.clone());
                        registry.register_overload(def, PRIORITY, move |s: &mut AppState, c| {
                            let f = script
                                .functions
                                .iter()
                                .find(|f| f.name == function)
                                .expect("the function declared the action");
                            s.call_script(&script, f, Args::for_function(f, c), c)
                                .map_err(seized_core::action::ActionError::Failed)
                        });
                    }
                }
                RegistryChange::Remove(script) => {
                    for (_, name) in declared_actions(&script) {
                        registry.unregister(name, PRIORITY);
                    }
                    for (_, _, id) in menu_items(&script) {
                        registry.unregister(&id, PRIORITY);
                    }
                }
                RegistryChange::AddPlugin(plugin) => {
                    crate::plugins::register_actions(registry, &plugin);
                }
                RegistryChange::RemovePlugin(plugin) => {
                    crate::plugins::unregister_actions(registry, &plugin);
                }
            }
        }
        // Customized ribbon entries of the actions that came or went appear or go.
        self.reload_ribbon();
    }

    /// Loads script `path` (AUTO-015, API-015): its actions are registered and its
    /// @register functions called; it is loaded again at every start until unloaded. A
    /// script of the same name already loaded is replaced only with `again`.
    pub fn load_script(&mut self, path: &Path, again: bool) -> Result<(), String> {
        let script = Arc::new(Script::load(path)?);
        if !script
            .functions
            .iter()
            .any(|f| f.tags.iter().any(|t| *t != Tag::Start))
        {
            return Err(format!(
                "{} declares no action, menu item, event handler or registration function",
                script.name
            ));
        }
        if let Some(old) = self.scripts.iter().find(|s| s.name == script.name).cloned() {
            if !again {
                return Err(format!(
                    "a script named {} is loaded already (RegisterAgain:1 replaces it)",
                    script.name
                ));
            }
            self.unload(&old)?;
        }
        for (_, name) in declared_actions(&script) {
            if let Some(other) = self
                .scripts
                .iter()
                .find(|s| declared_actions(s).any(|(_, n)| n == name))
            {
                return Err(format!("script {} declares {name} already", other.name));
            }
        }
        self.add_script(Arc::clone(&script));
        self.store_loaded_scripts()?;
        for f in script.tagged(&Tag::Register).cloned().collect::<Vec<_>>() {
            self.call_script(
                &script,
                &f,
                Args::Strings(Vec::new()),
                &mut ActionContext::new(),
            )?;
        }
        Ok(())
    }

    fn add_script(&mut self, script: Arc<Script>) {
        self.scripts.push(Arc::clone(&script));
        self.registry_changes.push(RegistryChange::Add(script));
        self.apply_registry_changes();
    }

    /// Unloads the script loaded from `path` (or named like its file): its @unregister
    /// functions run, its actions go and it is no longer loaded at start (AUTO-016).
    pub fn unload_script(&mut self, path: &Path) -> Result<(), String> {
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let script = self
            .scripts
            .iter()
            .find(|s| s.path == path || s.name == name)
            .cloned()
            .ok_or_else(|| format!("{} is not loaded", path.display()))?;
        self.unload(&script)?;
        self.store_loaded_scripts()
    }

    fn unload(&mut self, script: &Arc<Script>) -> Result<(), String> {
        for f in script.tagged(&Tag::Unregister).cloned().collect::<Vec<_>>() {
            if let Err(e) = self.call_script(
                script,
                &f,
                Args::Strings(Vec::new()),
                &mut ActionContext::new(),
            ) {
                self.log_message(modules::SCRIPTS, 2, Severity::Warning, &e, None);
            }
        }
        self.scripts.retain(|s| !Arc::ptr_eq(s, script));
        self.registry_changes
            .push(RegistryChange::Remove(Arc::clone(script)));
        self.apply_registry_changes();
        Ok(())
    }

    fn store_loaded_scripts(&mut self) -> Result<(), String> {
        let values = self
            .scripts
            .iter()
            .map(|s| Value::Text(s.path.display().to_string()))
            .collect();
        self.settings
            .set_values(LOADED_SETTING, values)
            .map_err(|e| e.to_string())?;
        self.persist_settings(false)
    }

    /// The scripts loaded at the last session, loaded again (AUTO-015). One that no longer
    /// compiles is left out with a system message and stays listed.
    pub fn restore_scripts(&mut self) {
        let paths: Vec<String> = self
            .settings
            .values(LOADED_SETTING)
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_text().filter(|t| !t.is_empty()).map(str::to_string))
            .collect();
        for p in paths {
            match Script::load(Path::new(&p)) {
                Ok(s) => self.add_script(Arc::new(s)),
                Err(e) => {
                    self.log_message(modules::SCRIPTS, 3, Severity::Warning, &e, None);
                }
            }
        }
    }

    /// Runs the handlers of event `name` in the loaded scripts and plugins; failures go to
    /// the system messages. An event raised while its own handlers run is dropped: a handler
    /// that opens a page on `page_opened` would never end.
    pub fn fire_event(&mut self, name: &str) {
        if self.events_running.iter().any(|e| e == name) {
            return;
        }
        self.events_running.push(name.to_string());
        self.fire_script_event(name);
        self.fire_plugin_event(name);
        self.events_running.pop();
    }

    /// Runs the @event `name` handlers of the loaded scripts.
    fn fire_script_event(&mut self, name: &str) {
        let tag = Tag::Event(name.to_string());
        let handlers: Vec<(Arc<Script>, Function)> = self
            .scripts
            .iter()
            .flat_map(|s| s.tagged(&tag).map(move |f| (Arc::clone(s), f.clone())))
            .collect();
        for (script, f) in handlers {
            if let Err(e) = self.call_script(
                &script,
                &f,
                Args::Strings(Vec::new()),
                &mut ActionContext::new(),
            ) {
                self.log_message(modules::SCRIPTS, 2, Severity::Warning, &e, None);
            }
        }
    }
}

/// The script actions (API-015).
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Param};
    const EXECUTE: &[Param] = &[
        Param::required("ScriptFile", "The script file, with its full path"),
        Param::optional(
            "Param1",
            "The first parameter of the start function; Param2, Param3, … follow",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "ExecuteScript",
            "Execute script",
            "Run the @start function of a script with the further parameters",
        )
        .params(EXECUTE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.execute_script(c).map_err(ActionError::Failed),
    );
    const REGISTER: &[Param] = &[
        Param::required("ScriptFile", "The script file, with its full path"),
        Param::optional(
            "RegisterAgain",
            "1 replaces a loaded script of the same name",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "RegisterScript",
            "Register script",
            "Load a script: its actions, menu items and event handlers stay until it is unloaded",
        )
        .params(REGISTER),
        |s: &mut AppState, c| {
            let file = c
                .get("ScriptFile")
                .ok_or(ActionError::InvalidArgument("ScriptFile is needed".into()))?;
            let again = c.get("RegisterAgain") == Some("1");
            s.load_script(Path::new(file), again)
                .map_err(ActionError::Failed)
        },
    );
    // AUTO-016: Run, Load and the loaded scripts, for people.
    r.register(
        ActionDef::new(
            "script.run",
            "Run script…",
            "Run the @start function of a script file",
        )
        // ADR-0195: it asks for a file or shows a dialog.
        .ui_only(),
        |s: &mut AppState, _| {
            let Some(file) = s
                .picker
                .open_file(&s.projects_dir, crate::picker::FileKind::Script)
            else {
                return Ok(());
            };
            let mut c = ActionContext::new().with("ScriptFile", file.display().to_string());
            s.execute_script(&mut c).map_err(ActionError::Failed)
        },
    );
    r.register(
        ActionDef::new(
            "script.load",
            "Load script…",
            "Load a script: its actions, menu items and event handlers stay until it is unloaded",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            let Some(file) = s
                .picker
                .open_file(&s.projects_dir, crate::picker::FileKind::Script)
            else {
                return Ok(());
            };
            let result = s.load_script(&file, false);
            if let Err(e) = &result {
                s.log_message(modules::SCRIPTS, 2, Severity::Warning, e, None);
            }
            result.map_err(ActionError::Failed)
        },
    );
    r.register(
        ActionDef::new(
            "script.scripts",
            "Scripts…",
            "The loaded scripts: run their menu items or unload them",
        )
        // ADR-0195: it asks for a file or shows a dialog.
        .ui_only(),
        |s: &mut AppState, _| {
            s.dialog = Some(crate::state::Dialog::Scripts);
            Ok(())
        },
    );
    const UNREGISTER: &[Param] = &[Param::required(
        "ScriptFile",
        "The script file, with its full path",
    )];
    r.register(
        ActionDef::new(
            "UnregisterScript",
            "Unregister script",
            "Unload a script: its actions go and it is no longer loaded at start",
        )
        .params(UNREGISTER),
        |s: &mut AppState, c| {
            let file = c
                .get("ScriptFile")
                .ok_or(ActionError::InvalidArgument("ScriptFile is needed".into()))?;
            s.unload_script(Path::new(file))
                .map_err(ActionError::Failed)
        },
    );
}

/// The Scripts dialog (AUTO-016): each loaded script with its file, its actions and its
/// menu items, and Unload. Returns whether it closes.
pub fn scripts_ui(state: &mut AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n) -> bool {
    if state.scripts.is_empty() {
        ui.weak(i.tr("No script is loaded."));
    }
    let mut unload = None;
    let mut run = None;
    egui::Grid::new("scripts").striped(true).show(ui, |ui| {
        for script in &state.scripts {
            ui.label(&script.name)
                .on_hover_text(script.path.display().to_string());
            let actions: Vec<&str> = declared_actions(script).map(|(_, n)| n).collect();
            ui.label(actions.join(", "));
            ui.horizontal(|ui| {
                for (_, text, id) in menu_items(script) {
                    if ui.button(text).clicked() {
                        run = Some(id);
                    }
                }
            });
            if ui.button(i.tr("Unload")).clicked() {
                unload = Some(script.path.clone());
            }
            ui.end_row();
        }
    });
    if let Some(id) = run {
        state.run_extension(&id);
    }
    if let Some(p) = unload
        && let Err(e) = state.unload_script(&p)
    {
        state.report_action_error(e);
    }
    ui.button(i.tr("Close")).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    fn write(dir: &Path, name: &str, source: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, source).unwrap();
        p
    }

    #[test]
    fn scripts_sort_texts_in_natural_order() {
        // ECS-032 AC for scripts: as an array and through the comparator.
        let e = engine(None);
        let sorted: rhai::Array = e
            .eval(r#"sort_natural(["text5", "text30", "text10", "text1", "text2"])"#)
            .unwrap();
        let sorted: Vec<String> = sorted
            .into_iter()
            .map(|d| d.into_string().unwrap())
            .collect();
        assert_eq!(sorted, ["text1", "text2", "text5", "text10", "text30"]);
        let by_comparator: rhai::Array = e
            .eval(
                r#"let a = ["text5", "text30", "text10", "text1", "text2"];
                   a.sort(|x, y| natural_compare(x, y));
                   a"#,
            )
            .unwrap();
        assert_eq!(by_comparator[3].clone().into_string().unwrap(), "text10");
        assert!(e.eval::<rhai::Array>("sort_natural([1, 2])").is_err());
    }

    #[test]
    fn tags_name_the_functions_roles() {
        let s = Script::compile(
            Path::new("t.rhai"),
            r#"
            /// Runs once.
            /// @start
            fn main(a, b) { a + b }
            /// @action MyScriptAction
            /// @menu "Do it"
            fn act(context) { #{} }
            fn helper() {}
            "#,
        )
        .unwrap();
        assert_eq!(s.start().unwrap().params, ["a", "b"]);
        let act = s
            .tagged(&Tag::Action("MyScriptAction".into()))
            .next()
            .unwrap();
        assert_eq!(act.tags[1], Tag::Menu("Do it".into()));
        assert!(Script::compile(Path::new("t.rhai"), "/// @frobnicate\nfn f() {}").is_err());
        let none = Script::compile(Path::new("t.rhai"), "fn f() {}").unwrap();
        assert!(none.start().is_err());
    }

    #[test]
    fn a_module_outside_the_whitelist_fails_to_load() {
        // AUTO-010 acceptance: a script referencing an unlisted module fails to load.
        let e =
            Script::compile(Path::new("t.rhai"), "import \"fs\" as fs;\nfn f() {}").unwrap_err();
        assert!(e.contains("'fs' is not available"), "{e}");
        assert!(
            Script::compile(
                Path::new("t.rhai"),
                "import \"seized\" as s;\n/// @start\nfn f() { s::message(\"hi\") }"
            )
            .is_ok()
        );
    }

    #[test]
    fn a_start_function_needs_all_its_parameters() {
        // AUTO-011 acceptance: three string arguments, two given: not run, an error logged.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = write(
            tmp.path(),
            "three.rhai",
            "/// @start\nfn main(a, b, c) { set_string(\"user.identity.name\", a + b + c); }",
        );
        let mut c = ActionContext::from([
            ("ScriptFile", file.to_str().unwrap()),
            ("Param1", "d"),
            ("Param2", "e"),
        ]);
        let e = s.execute_script(&mut c).unwrap_err();
        assert!(e.contains("needs 3 parameter(s), 2 given"), "{e}");
        c.set("Param3", "x");
        s.execute_script(&mut c).unwrap();
        assert_eq!(s.settings.text("user.identity.name"), "dex");
    }

    #[test]
    fn scripts_run_actions_and_read_and_write_settings() {
        // AUTO-012: an action with its parameters through a calling context, its results
        // read back; AUTO-013: a boolean user setting set by a script reads back.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let file = write(
            tmp.path(),
            "s.rhai",
            r#"
            /// @start
            fn main() {
                let r = execute("selectionset", #{ TYPE: "PROJECT" });
                set_bool("USER.GRAPHICS.SHOW_INVISIBLE", !get_bool("user.graphics.show_invisible"));
                message("project " + r.PROJECT);
                print("printed");
                let sel = selection();
                if sel.project != r.PROJECT { throw "selection differs"; }
            }
            "#,
        );
        let grid = s.settings.bool("user.graphics.show_invisible");
        s.execute_script(&mut ActionContext::from([(
            "ScriptFile",
            file.to_str().unwrap(),
        )]))
        .unwrap();
        assert_eq!(s.settings.bool("user.graphics.show_invisible"), !grid);
        // Project settings are refused; a failing action fails the script.
        let bad = write(
            tmp.path(),
            "bad.rhai",
            "/// @start\nfn main() { set_bool(\"project.x\", true) }",
        );
        let e = s
            .execute_script(&mut ActionContext::from([(
                "ScriptFile",
                bad.to_str().unwrap(),
            )]))
            .unwrap_err();
        assert!(e.contains("project setting"), "{e}");
        let unknown = write(
            tmp.path(),
            "unknown.rhai",
            "/// @start\nfn main() { execute(\"no.such.action\") }",
        );
        assert!(
            s.execute_script(&mut ActionContext::from([(
                "ScriptFile",
                unknown.to_str().unwrap()
            )]))
            .is_err()
        );
    }

    #[test]
    fn a_start_function_may_take_the_calling_context() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = write(
            tmp.path(),
            "ctx.rhai",
            "/// @start\nfn main(context) { #{ result: context.who + \"!\" } }",
        );
        let mut c = ActionContext::from([("ScriptFile", file.to_str().unwrap()), ("who", "me")]);
        s.execute_script(&mut c).unwrap();
        assert_eq!(c.get("result"), Some("me!"));
    }

    const DECLARING: &str = r#"
        /// @register
        fn registered() { set_string("user.identity.code", "registered"); }
        /// @unregister
        fn unregistered() { set_string("user.identity.code", "unregistered"); }
        /// @action MyScriptAction
        fn act(context) { #{ result: "ran with " + context.who } }
        /// @event startup
        fn started() { set_string("user.identity.phone", "started"); }
    "#;

    #[test]
    fn a_loaded_scripts_action_runs_from_the_command_line_after_a_restart() {
        // AUTO-015 acceptance (T6.27): load a script declaring MyScriptAction, restart,
        // call it from the command line; AUTO-014: @register runs once at registration;
        // AUTO-016: unloaded, a restart no longer registers it.
        use seized_core::action::Channel;
        let tmp = tempfile::tempdir().unwrap();
        let file = write(tmp.path(), "mine.rhai", DECLARING);
        {
            let mut s = test_state(tmp.path());
            let mut c = ActionContext::from([("ScriptFile", file.to_str().unwrap())]);
            s.run_action(Some(Channel::CommandLine), "RegisterScript", &mut c)
                .unwrap();
            assert_eq!(s.settings.text("user.identity.code"), "registered");
            // Loaded again: refused, unless RegisterAgain.
            assert!(
                s.run_action(Some(Channel::CommandLine), "RegisterScript", &mut c)
                    .is_err()
            );
            c.set("RegisterAgain", "1");
            s.run_action(Some(Channel::CommandLine), "RegisterScript", &mut c)
                .unwrap();
            assert_eq!(s.scripts.len(), 1);
        }
        let mut s = test_state(tmp.path());
        s.restore_scripts();
        s.fire_script_event(STARTUP);
        assert_eq!(s.settings.text("user.identity.phone"), "started");
        let mut c = ActionContext::from([("who", "me")]);
        s.run_action(Some(Channel::CommandLine), "MyScriptAction", &mut c)
            .unwrap();
        assert_eq!(c.get("result"), Some("ran with me"));
        // A script calls it like any action.
        let caller = write(
            tmp.path(),
            "caller.rhai",
            "/// @start\nfn main() { let r = execute(\"MyScriptAction\", #{ who: \"script\" }); set_string(\"user.identity.email\", r.result); }",
        );
        s.execute_script(&mut ActionContext::from([(
            "ScriptFile",
            caller.to_str().unwrap(),
        )]))
        .unwrap();
        assert_eq!(s.settings.text("user.identity.email"), "ran with script");
        s.run_action(
            Some(Channel::CommandLine),
            "UnregisterScript",
            &mut ActionContext::from([("ScriptFile", file.to_str().unwrap())]),
        )
        .unwrap();
        assert_eq!(s.settings.text("user.identity.code"), "unregistered");
        assert!(
            s.run_action(
                Some(Channel::CommandLine),
                "MyScriptAction",
                &mut ActionContext::new()
            )
            .is_err()
        );
        drop(s);
        let mut s = test_state(tmp.path());
        s.restore_scripts();
        assert!(s.actions.get("MyScriptAction").is_none());
    }

    #[test]
    fn a_script_action_replaces_a_built_in_one_until_unloaded() {
        // ADR-0092 overloading: the script's action wins; unloading brings the built-in back.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = write(
            tmp.path(),
            "over.rhai",
            "/// @action selectionset\nfn sel(context) { #{ PROJECT: \"from script\" } }",
        );
        s.load_script(&file, false).unwrap();
        let mut c = ActionContext::from([("TYPE", "PROJECT")]);
        s.run_action(None, "selectionset", &mut c).unwrap();
        assert_eq!(c.get("PROJECT"), Some("from script"));
        s.unload_script(&file).unwrap();
        let mut c = ActionContext::from([("TYPE", "PROJECT")]);
        s.run_action(None, "selectionset", &mut c).unwrap();
        assert_eq!(c.get("PROJECT"), Some(""));
        // A script declaring nothing cannot be loaded.
        let plain = write(tmp.path(), "plain.rhai", "/// @start\nfn main() {}");
        assert!(s.load_script(&plain, false).is_err());
    }

    #[test]
    fn a_script_loaded_by_an_action_run_from_a_script_registers_afterwards() {
        // The registry is in use while a script runs an action: the load waits until the
        // outermost action returns.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = write(tmp.path(), "mine.rhai", DECLARING);
        let loader = write(
            tmp.path(),
            "loader.rhai",
            &format!(
                "/// @start\nfn main() {{ execute(\"RegisterScript\", #{{ ScriptFile: {:?} }}); }}",
                file.to_str().unwrap()
            ),
        );
        s.run_action(
            None,
            "ExecuteScript",
            &mut ActionContext::from([("ScriptFile", loader.to_str().unwrap())]),
        )
        .unwrap();
        assert!(s.registry_changes.is_empty());
        assert!(s.actions.get("MyScriptAction").is_some());
    }

    #[test]
    fn a_script_exports_all_pages_to_pdf() {
        // T6.27 acceptance: a script exports every page of the project to PDF.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        for n in ["1", "2"] {
            s.create_page(n, seized_core::PageType::SchematicMultiLine, "", "", "")
                .unwrap();
        }
        let pdf = tmp.path().join("all.pdf");
        let file = write(
            tmp.path(),
            "export.rhai",
            "/// @start\nfn main(file) { execute(\"project.export_pdf\", #{ file: file, entire: \"1\" }); }",
        );
        s.execute_script(&mut ActionContext::from([
            ("ScriptFile", file.to_str().unwrap()),
            ("Param1", pdf.to_str().unwrap()),
        ]))
        .unwrap();
        let bytes = std::fs::read(&pdf).unwrap();
        assert!(bytes.starts_with(b"%PDF"));
        let count = |needle: &[u8]| bytes.windows(needle.len()).filter(|w| *w == needle).count();
        assert_eq!(count(b"/Type/Page") - count(b"/Type/Pages"), 2);
        assert!(s.dialog.is_none());
    }

    #[test]
    fn an_endless_script_is_stopped() {
        // The operation limit ends a runaway script; checked with a small limit to keep the
        // test quick.
        let script =
            Script::compile(Path::new("loop.rhai"), "/// @start\nfn main() { loop { } }").unwrap();
        let mut e = engine(None);
        e.set_max_operations(10_000);
        let r = e.call_fn::<Dynamic>(&mut Scope::new(), &script.ast, "main", ());
        assert!(matches!(
            *r.unwrap_err(),
            EvalAltResult::ErrorTooManyOperations(_)
        ));
    }
}
