//! Actions: named, user-invokable operations (ADR-0003, spec UI-025, AUTO-017).
//!
//! The ribbon and menu bar (`ribbon`), keyboard shortcuts, scripts and the command line all invoke the
//! same actions by their stable string id (e.g. `project.new`). The registry is generic
//! over the state `S` the handlers operate on, so the GUI and the CLI can each provide
//! their own state type.

use std::collections::BTreeMap;
use std::fmt;

/// The calling context of an action (API-007): named string parameters, spelled exactly as
/// given (`/key:value` on the command line), and the results the action adds to them, plus
/// an optional object reference the action works on. A context belongs to one call: create
/// a fresh one for each call, as running an action may change it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionContext {
    params: BTreeMap<String, String>,
    /// The stored object the call is about (a project, function, macro box, …), for the
    /// actions that document one.
    pub object: Option<crate::object::ObjectId>,
}

/// The well-known result parameter (API-007): the textual answer of an action.
pub const RESULT: &str = "result";

impl ActionContext {
    pub fn new() -> Self {
        Self::default()
    }

    /// With parameter `name` set to `value`.
    pub fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        self.set(name, value);
        self
    }

    /// Parameter `name`, as given.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.params.get(name).map(String::as_str)
    }

    /// Parameter `name` read into `target` (API-007): false, and `target` unchanged, when
    /// the parameter is missing or does not parse as a `T`.
    pub fn read<T: std::str::FromStr>(&self, name: &str, target: &mut T) -> bool {
        match self.get(name).map(str::parse) {
            Some(Ok(v)) => {
                *target = v;
                true
            }
            _ => false,
        }
    }

    /// Adds parameter `name`, or replaces its value (an action's results go back this way).
    pub fn set(&mut self, name: &str, value: impl Into<String>) {
        self.params.insert(name.to_string(), value.into());
    }

    pub fn remove(&mut self, name: &str) -> Option<String> {
        self.params.remove(name)
    }

    /// The parameters, by name.
    pub fn params(&self) -> impl Iterator<Item = (&str, &str)> {
        self.params.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    pub fn is_empty(&self) -> bool {
        self.params.is_empty() && self.object.is_none()
    }
}

impl ActionContext {
    /// The command line that runs action `id` with this context's parameters (ADR-0092):
    /// the id, then `/name:value` (or `/name` for an empty value), quoted when it holds a
    /// blank. [`parse_command_line`] reads it back.
    pub fn command_line(&self, id: &str) -> String {
        let mut out = id.to_string();
        for (k, v) in self.params() {
            let word = if v.is_empty() {
                format!("/{k}")
            } else {
                format!("/{k}:{v}")
            };
            out.push(' ');
            if word.contains(' ') {
                out.push_str(&format!("\"{word}\""));
            } else {
                out.push_str(&word);
            }
        }
        out
    }
}

/// The words of a command line: blanks separate them, double quotes keep blanks inside one
/// (the quotes are dropped).
pub fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(word);
    }
    out
}

/// A parameter word (`/name:value`, `-name:value`, `--name`; AUTO-008): its name and
/// value, none without a colon.
pub fn parameter(word: &str) -> Option<(&str, Option<&str>)> {
    let body = word
        .strip_prefix("--")
        .or_else(|| word.strip_prefix('/'))
        .or_else(|| word.strip_prefix('-'))?;
    Some(match body.split_once(':') {
        Some((name, value)) => (name, Some(value)),
        None => (body, None),
    })
}

/// A command line (ADR-0092: a customized ribbon command, a scripted call): its first word
/// is the action's id, every later word a parameter.
pub fn parse_command_line(text: &str) -> Result<(String, ActionContext), String> {
    let mut words = words(text).into_iter();
    let id = words.next().ok_or("The command line names no action")?;
    if parameter(&id).is_some() {
        return Err(format!(
            "The command line starts with a parameter, not an action: {id}"
        ));
    }
    let mut ctx = ActionContext::new();
    for w in words {
        let (name, value) = parameter(&w).ok_or_else(|| format!("Not a parameter: {w}"))?;
        ctx.set(name, value.unwrap_or(""));
    }
    Ok((id, ctx))
}

impl<K: Into<String>, V: Into<String>, const N: usize> From<[(K, V); N]> for ActionContext {
    fn from(pairs: [(K, V); N]) -> Self {
        pairs
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect()
    }
}

impl FromIterator<(String, String)> for ActionContext {
    fn from_iter<I: IntoIterator<Item = (String, String)>>(iter: I) -> Self {
        Self {
            params: iter.into_iter().collect(),
            object: None,
        }
    }
}

/// Error returned by an action handler (API-059).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionError {
    /// No action with this id is registered.
    Unknown(String),
    /// The action exists but is not available in the current state.
    Disabled(String),
    /// The user has no right to it (ADR-0117).
    Denied(String),
    /// The action is not offered on the channel it was called through (AUTO-017).
    Unsupported(String, Channel),
    /// A parameter is missing or invalid.
    InvalidArgument(String),
    /// A facility the action needs cannot be created (an editor, a window, …).
    Application(String),
    /// The handler ran and failed.
    Failed(String),
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ActionError::Unknown(id) => write!(f, "unknown action '{id}'"),
            ActionError::Disabled(id) => write!(f, "action '{id}' is not available"),
            ActionError::Denied(id) => {
                write!(f, "action '{id}' is blocked by the rights settings")
            }
            ActionError::Unsupported(id, c) => {
                write!(f, "action '{id}' is not supported from the {}", c.name())
            }
            ActionError::InvalidArgument(msg) => write!(f, "invalid argument: {msg}"),
            ActionError::Application(msg) => write!(f, "{msg}"),
            ActionError::Failed(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for ActionError {}

pub type ActionResult = Result<(), ActionError>;

/// A way into the actions besides the program's own menus and ribbon (AUTO-017).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Channel {
    CommandLine,
    Script,
    /// A predefined command of the ribbon customization.
    Ribbon,
}

impl Channel {
    pub const ALL: [Channel; 3] = [Channel::CommandLine, Channel::Script, Channel::Ribbon];

    pub fn name(self) -> &'static str {
        match self {
            Channel::CommandLine => "command line",
            Channel::Script => "scripts",
            Channel::Ribbon => "ribbon customization",
        }
    }
}

/// The channels an action is offered on (AUTO-017's matrix).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Channels {
    pub command_line: bool,
    pub script: bool,
    pub ribbon: bool,
}

impl Channels {
    /// Every channel: the program's own commands (ADR-0092).
    pub const ALL: Channels = Channels {
        command_line: true,
        script: true,
        ribbon: true,
    };

    pub const fn new(command_line: bool, script: bool, ribbon: bool) -> Channels {
        Channels {
            command_line,
            script,
            ribbon,
        }
    }

    pub fn offers(self, c: Channel) -> bool {
        match c {
            Channel::CommandLine => self.command_line,
            Channel::Script => self.script,
            Channel::Ribbon => self.ribbon,
        }
    }
}

/// One parameter of an action, as its documentation names it (API-058).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Param {
    /// The name, case-sensitive (AUTO-017).
    pub name: &'static str,
    pub description: &'static str,
    pub optional: bool,
    /// The value an omitted optional parameter takes; empty: none.
    pub default: &'static str,
    /// The values it accepts; empty: any.
    pub allowed: &'static [&'static str],
}

impl Param {
    /// A required parameter.
    pub const fn required(name: &'static str, description: &'static str) -> Param {
        Param {
            name,
            description,
            optional: false,
            default: "",
            allowed: &[],
        }
    }

    /// An optional parameter with its default.
    pub const fn optional(
        name: &'static str,
        description: &'static str,
        default: &'static str,
    ) -> Param {
        Param {
            name,
            description,
            optional: true,
            default,
            allowed: &[],
        }
    }

    /// The parameter restricted to `allowed` values.
    pub const fn one_of(mut self, allowed: &'static [&'static str]) -> Param {
        self.allowed = allowed;
        self
    }
}
type Handler<S> = Box<dyn Fn(&mut S, &mut ActionContext) -> ActionResult>;
type Predicate<S> = Box<dyn Fn(&S) -> bool>;

/// Static description of an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionDef {
    /// Stable id, `area.verb` style. Never changes once published.
    pub id: &'static str,
    /// Default (English) label; also the translation key fallback.
    pub label: &'static str,
    /// Short help text shown as tooltip and in the find-command search.
    pub description: &'static str,
    /// Default keyboard shortcut in egui notation, e.g. `Ctrl+N`.
    pub shortcut: Option<&'static str>,
    /// Its parameters (API-058).
    pub params: &'static [Param],
    /// Where besides the program's own menus it can be called (AUTO-017).
    pub channels: Channels,
    /// Where its shortcut works (ADR-0169).
    pub scope: KeyScope,
    /// What it does beyond reading, when declared (ADR-0197); else [`ActionDef::effect`] infers
    /// it from its parameters.
    pub declared_effect: Option<Effect>,
    /// Only for people at the window (a dialog, a view): not offered to agents (ADR-0195).
    pub ui_only: bool,
}

/// What an action does, and so the profile an agent session needs to call it (ADR-0197): each
/// level includes the ones before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Effect {
    /// Reads the project.
    Read,
    /// Changes the open project.
    Edit,
    /// Also writes files inside the project folder.
    Files,
    /// Also acts outside the project: other files, mail, programs, network.
    External,
}

impl Effect {
    pub const KEYS: &'static [&'static str] = &["read", "edit", "files", "external"];

    pub fn of(key: &str) -> Option<Effect> {
        match key {
            "read" => Some(Effect::Read),
            "edit" => Some(Effect::Edit),
            "files" => Some(Effect::Files),
            "external" => Some(Effect::External),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        Effect::KEYS[self as usize]
    }
}

/// Where an action's shortcut works (ADR-0169): everywhere, or in one environment, where it
/// shadows a binding of the same key of a wider one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PartialOrd, Ord)]
pub enum KeyScope {
    #[default]
    Global,
    /// The mouse is over the 3D view.
    View3d,
    /// The mouse is over the 3D view of a harness workspace, workdesk or cablespace
    /// (HPRJ-005).
    Harness3d,
    /// One of the harness windows is worked in: a 3D document, a nailboard or cable drawing,
    /// or a library part's 2D or 3D window (HPRJ-003, HLIB-004). Their common commands act in
    /// the one worked in.
    Harness,
    /// A nailboard or cable drawing is worked in (HPRJ-004).
    HarnessDrawing,
    /// The mouse is over the harness library window (HLIB-004).
    HarnessLibrary,
    /// A command of a harness window waits for points or places a part (HPRJ-005).
    HarnessPlacing,
    /// The mouse is over the harness project's structure (HPRJ-003).
    HarnessStructure,
}

impl KeyScope {
    pub const ALL: [KeyScope; 8] = [
        KeyScope::Global,
        KeyScope::View3d,
        KeyScope::Harness3d,
        KeyScope::Harness,
        KeyScope::HarnessDrawing,
        KeyScope::HarnessLibrary,
        KeyScope::HarnessPlacing,
        KeyScope::HarnessStructure,
    ];

    pub fn label(self) -> &'static str {
        match self {
            KeyScope::Global => "Windows",
            KeyScope::View3d => "3D view",
            KeyScope::Harness3d => "Harness 3D view",
            KeyScope::Harness => "Harness windows",
            KeyScope::HarnessDrawing => "Nailboard and cable drawing",
            KeyScope::HarnessLibrary => "Harness library window",
            KeyScope::HarnessPlacing => "Placing in harness windows",
            KeyScope::HarnessStructure => "Harness project structure",
        }
    }
}

impl ActionDef {
    /// An action without parameters, offered on every channel.
    pub const fn new(id: &'static str, label: &'static str, description: &'static str) -> Self {
        ActionDef {
            id,
            label,
            description,
            shortcut: None,
            params: &[],
            channels: Channels::ALL,
            scope: KeyScope::Global,
            declared_effect: None,
            ui_only: false,
        }
    }

    /// Declares what it does (ADR-0197).
    pub const fn effect(mut self, effect: Effect) -> Self {
        self.declared_effect = Some(effect);
        self
    }

    /// Only for people at the window: not offered to agents (ADR-0195).
    pub const fn ui_only(mut self) -> Self {
        self.ui_only = true;
        self
    }

    pub const fn scope(mut self, scope: KeyScope) -> Self {
        self.scope = scope;
        self
    }

    pub const fn shortcut(mut self, shortcut: Option<&'static str>) -> Self {
        self.shortcut = shortcut;
        self
    }

    pub const fn params(mut self, params: &'static [Param]) -> Self {
        self.params = params;
        self
    }

    pub const fn channels(mut self, channels: Channels) -> Self {
        self.channels = channels;
        self
    }
}

/// One registration of an action: an overload of its id (API-006).
struct Entry<S> {
    priority: i32,
    def: ActionDef,
    handler: Handler<S>,
    enabled: Option<Predicate<S>>,
}

/// Registry of all actions for a state type `S`. An id may have several registrations
/// with different overload priorities; the highest is the action (API-006).
/// Whether the state may run an action, called through a channel (none: the program's own
/// menus); rights management's check (ADR-0117).
type Guard<S> = Box<dyn Fn(&S, &ActionDef, Option<Channel>) -> bool>;

pub struct ActionRegistry<S> {
    /// Per id, its registrations by ascending priority.
    entries: BTreeMap<&'static str, Vec<Entry<S>>>,
    guard: Option<Guard<S>>,
}

impl<S> Default for ActionRegistry<S> {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            guard: None,
        }
    }
}

impl<S> ActionRegistry<S> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a built-in action (priority 0). Panics on a second built-in registration
    /// of the id: that is a programming error.
    pub fn register(
        &mut self,
        def: ActionDef,
        handler: impl Fn(&mut S, &mut ActionContext) -> ActionResult + 'static,
    ) -> &mut Self {
        let id = def.id;
        assert!(
            !self
                .entries
                .get(id)
                .is_some_and(|v| v.iter().any(|e| e.priority == 0)),
            "duplicate action id '{id}'"
        );
        self.register_overload(def, 0, handler)
    }

    /// Registers an overload of `def.id` at `priority` (API-006: add-ins and scripts); one
    /// already registered at that priority is replaced. The highest priority is the action.
    pub fn register_overload(
        &mut self,
        def: ActionDef,
        priority: i32,
        handler: impl Fn(&mut S, &mut ActionContext) -> ActionResult + 'static,
    ) -> &mut Self {
        let list = self.entries.entry(def.id).or_default();
        list.retain(|e| e.priority != priority);
        let at = list.partition_point(|e| e.priority < priority);
        list.insert(
            at,
            Entry {
                priority,
                def,
                handler: Box::new(handler),
                enabled: None,
            },
        );
        self
    }

    /// Removes the registration of `id` at `priority`, bringing back the next lower one
    /// (API-006). False when there was none.
    pub fn unregister(&mut self, id: &str, priority: i32) -> bool {
        let Some(list) = self.entries.get_mut(id) else {
            return false;
        };
        let before = list.len();
        list.retain(|e| e.priority != priority);
        let removed = list.len() < before;
        if list.is_empty() {
            self.entries.remove(id);
        }
        removed
    }

    /// The registration that runs: the highest priority.
    fn top(&self, id: &str) -> Option<&Entry<S>> {
        self.entries.get(id).and_then(|v| v.last())
    }

    /// Attaches an availability predicate to the registration of `id` that runs (API-008).
    pub fn enabled_when(&mut self, id: &str, pred: impl Fn(&S) -> bool + 'static) -> &mut Self {
        let entry = self
            .entries
            .get_mut(id)
            .and_then(|v| v.last_mut())
            .unwrap_or_else(|| panic!("enabled_when: unknown action '{id}'"));
        entry.enabled = Some(Box::new(pred));
        self
    }

    /// The action `id` (API-009: none when it does not exist).
    pub fn get(&self, id: &str) -> Option<&ActionDef> {
        self.top(id).map(|e| &e.def)
    }

    pub fn is_enabled(&self, state: &S, id: &str) -> bool {
        self.top(id).is_some_and(|e| {
            self.allowed(state, &e.def, None) && e.enabled.as_ref().is_none_or(|p| p(state))
        })
    }

    /// Sets the check every action passes before it is enabled or runs (ADR-0117): a denied
    /// action is disabled, never run.
    pub fn set_guard(&mut self, guard: impl Fn(&S, &ActionDef, Option<Channel>) -> bool + 'static) {
        self.guard = Some(Box::new(guard));
    }

    /// Whether the check lets the program itself run action `id`, available now or not.
    pub fn is_allowed(&self, state: &S, id: &str) -> bool {
        self.top(id)
            .is_some_and(|e| self.allowed(state, &e.def, None))
    }

    fn allowed(&self, state: &S, def: &ActionDef, channel: Option<Channel>) -> bool {
        self.guard.as_ref().is_none_or(|g| g(state, def, channel))
    }

    /// Runs action `id` from the program itself (menus, ribbon, shortcuts).
    pub fn execute(&self, state: &mut S, id: &str, ctx: &mut ActionContext) -> ActionResult {
        self.run(state, id, ctx, None)
    }

    fn run(
        &self,
        state: &mut S,
        id: &str,
        ctx: &mut ActionContext,
        channel: Option<Channel>,
    ) -> ActionResult {
        let entry = self
            .top(id)
            .ok_or_else(|| ActionError::Unknown(id.to_string()))?;
        if !self.allowed(state, &entry.def, channel) {
            return Err(ActionError::Denied(id.to_string()));
        }
        if entry.enabled.as_ref().is_some_and(|p| !p(state)) {
            return Err(ActionError::Disabled(id.to_string()));
        }
        (entry.handler)(state, ctx)
    }

    /// Runs action `id` called through `channel`: refused when the action is not offered
    /// there (AUTO-017).
    pub fn execute_via(
        &self,
        channel: Channel,
        state: &mut S,
        id: &str,
        ctx: &mut ActionContext,
    ) -> ActionResult {
        let def = self
            .get(id)
            .ok_or_else(|| ActionError::Unknown(id.to_string()))?;
        if !def.channels.offers(channel) {
            return Err(ActionError::Unsupported(id.to_string(), channel));
        }
        self.run(state, id, ctx, Some(channel))
    }

    /// All action definitions (the registrations that run), sorted by id.
    pub fn defs(&self) -> impl Iterator<Item = &ActionDef> {
        self.entries
            .values()
            .filter_map(|v| v.last())
            .map(|e| &e.def)
    }

    /// The action catalogue (API-058): every action with its purpose, channels and
    /// parameters, as Markdown.
    pub fn catalogue(&self) -> String {
        let mut out = String::from(
            "# Action catalogue\n\nGenerated from the action registry (ADR-0092); do not edit by hand.\n\n",
        );
        for d in self.defs() {
            out.push_str(&format!("## `{}`\n\n{}", d.id, d.label));
            if !d.description.is_empty() {
                out.push_str(&format!(": {}", d.description));
            }
            out.push_str("\n\n");
            let channels: Vec<&str> = Channel::ALL
                .iter()
                .filter(|c| d.channels.offers(**c))
                .map(|c| c.name())
                .collect();
            out.push_str(&format!(
                "Channels: {}.",
                if channels.is_empty() {
                    "the program's menus only".to_string()
                } else {
                    format!("menus, {}", channels.join(", "))
                }
            ));
            match (d.shortcut, d.scope) {
                (Some(k), KeyScope::Global) => out.push_str(&format!(" Shortcut: {k}.")),
                (Some(k), KeyScope::View3d) => {
                    out.push_str(&format!(" Shortcut: {k} (in the 3D view)."));
                }
                (Some(k), KeyScope::Harness3d) => out.push_str(&format!(
                    " Shortcut: {k} (in the 3D view of a harness document)."
                )),
                (Some(k), KeyScope::HarnessDrawing) => out.push_str(&format!(
                    " Shortcut: {k} (in a nailboard or cable drawing)."
                )),
                (Some(k), KeyScope::Harness) => {
                    out.push_str(&format!(" Shortcut: {k} (in the harness windows)."));
                }
                (Some(k), KeyScope::HarnessLibrary) => {
                    out.push_str(&format!(" Shortcut: {k} (in the harness library window)."));
                }
                (Some(k), KeyScope::HarnessPlacing) => out.push_str(&format!(
                    " Shortcut: {k} (while something is placed in a harness window)."
                )),
                (Some(k), KeyScope::HarnessStructure) => {
                    out.push_str(&format!(
                        " Shortcut: {k} (in the harness project structure)."
                    ));
                }
                (None, _) => {}
            }
            out.push_str("\n\n");
            if !d.params.is_empty() {
                out.push_str("| Parameter | Description | Optional | Default | Values |\n|---|---|---|---|---|\n");
                for p in d.params {
                    out.push_str(&format!(
                        "| `{}` | {} | {} | {} | {} |\n",
                        p.name,
                        p.description,
                        if p.optional { "yes" } else { "no" },
                        p.default,
                        p.allowed.join(", ")
                    ));
                }
                out.push('\n');
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Counter {
        n: i32,
        locked: bool,
    }

    fn def(id: &'static str) -> ActionDef {
        ActionDef::new(id, id, "")
    }

    fn registry() -> ActionRegistry<Counter> {
        let mut r = ActionRegistry::new();
        r.register(def("counter.inc"), |s: &mut Counter, _| {
            s.n += 1;
            Ok(())
        });
        r.register(def("counter.add"), |s: &mut Counter, a| {
            let by: i32 = a
                .get("by")
                .ok_or_else(|| ActionError::Failed("missing 'by'".into()))?
                .parse()
                .map_err(|_| ActionError::Failed("bad number".into()))?;
            s.n += by;
            Ok(())
        });
        r.enabled_when("counter.inc", |s| !s.locked);
        r
    }

    #[test]
    fn executes_by_id_with_args() {
        let r = registry();
        let mut s = Counter::default();
        r.execute(&mut s, "counter.inc", &mut ActionContext::new())
            .unwrap();
        let mut args = ActionContext::from([("by", "5")]);
        r.execute(&mut s, "counter.add", &mut args).unwrap();
        assert_eq!(s.n, 6);
    }

    #[test]
    fn unknown_and_disabled_are_errors() {
        let r = registry();
        let mut s = Counter {
            locked: true,
            ..Default::default()
        };
        assert_eq!(
            r.execute(&mut s, "nope", &mut ActionContext::new()),
            Err(ActionError::Unknown("nope".into()))
        );
        assert!(!r.is_enabled(&s, "counter.inc"));
        assert_eq!(
            r.execute(&mut s, "counter.inc", &mut ActionContext::new()),
            Err(ActionError::Disabled("counter.inc".into()))
        );
        assert_eq!(s.n, 0);
    }

    #[test]
    #[should_panic(expected = "duplicate action id")]
    fn duplicate_ids_panic() {
        let mut r = registry();
        r.register(def("counter.inc"), |_, _| Ok(()));
    }

    #[test]
    fn the_higher_overload_runs_and_removing_it_restores_the_lower() {
        // API-006 acceptance.
        let mut r = registry();
        r.register_overload(def("counter.inc"), 10, |s: &mut Counter, _| {
            s.n += 100;
            Ok(())
        });
        let mut s = Counter::default();
        r.execute(&mut s, "counter.inc", &mut ActionContext::new())
            .unwrap();
        assert_eq!(s.n, 100);
        // The same priority again replaces it.
        r.register_overload(def("counter.inc"), 10, |s: &mut Counter, _| {
            s.n += 1000;
            Ok(())
        });
        r.execute(&mut s, "counter.inc", &mut ActionContext::new())
            .unwrap();
        assert_eq!(s.n, 1100);
        assert!(r.unregister("counter.inc", 10));
        r.execute(&mut s, "counter.inc", &mut ActionContext::new())
            .unwrap();
        assert_eq!(s.n, 1101, "the built-in again");
        assert!(!r.unregister("counter.inc", 10));
    }

    #[test]
    fn results_go_back_through_the_context() {
        // API-007 acceptance: two parameters in, a third out; API-009: a missing action.
        let mut r: ActionRegistry<Counter> = ActionRegistry::new();
        r.register(def("math.add"), |_, c| {
            let (mut a, mut b) = (0i64, 0i64);
            if !c.read("a", &mut a) || !c.read("b", &mut b) {
                return Err(ActionError::InvalidArgument("a and b are numbers".into()));
            }
            c.set(RESULT, (a + b).to_string());
            Ok(())
        });
        let mut s = Counter::default();
        let mut c = ActionContext::from([("a", "2"), ("b", "3")]);
        r.execute(&mut s, "math.add", &mut c).unwrap();
        assert_eq!(c.get(RESULT), Some("5"));
        let mut kept = 7i64;
        assert!(!c.read("missing", &mut kept));
        assert_eq!(kept, 7, "unchanged when not found");
        assert!(r.get("math.nope").is_none());
        assert!(matches!(
            r.execute(&mut s, "math.add", &mut ActionContext::from([("a", "x")])),
            Err(ActionError::InvalidArgument(_))
        ));
    }

    #[test]
    fn channels_refuse_what_they_do_not_offer() {
        // AUTO-017: an action offered to scripts only is refused from the command line.
        let mut r: ActionRegistry<Counter> = ActionRegistry::new();
        r.register(
            def("GetProperty").channels(Channels::new(false, true, false)),
            |_, _| Ok(()),
        );
        let mut s = Counter::default();
        assert_eq!(
            r.execute_via(
                Channel::CommandLine,
                &mut s,
                "GetProperty",
                &mut ActionContext::new()
            ),
            Err(ActionError::Unsupported(
                "GetProperty".into(),
                Channel::CommandLine
            ))
        );
        assert!(
            r.execute_via(
                Channel::Script,
                &mut s,
                "GetProperty",
                &mut ActionContext::new()
            )
            .is_ok()
        );
    }

    #[test]
    fn the_catalogue_documents_every_action() {
        // API-058.
        const PARAMS: &[Param] = &[
            Param::required("file", "The file"),
            Param::optional("mode", "How", "fast").one_of(&["fast", "slow"]),
        ];
        let mut r = registry();
        r.register(def("doc.me").params(PARAMS), |_, _| Ok(()));
        let c = r.catalogue();
        for id in ["counter.inc", "counter.add", "doc.me"] {
            assert!(c.contains(&format!("## `{id}`")), "{id}");
        }
        assert!(c.contains("| `mode` | How | yes | fast | fast, slow |"));
    }

    #[test]
    fn command_lines_read_and_write() {
        // ADR-0092: a command line names the action, then its parameters; quotes keep blanks.
        let (id, c) =
            parse_command_line(r#"insert.symbol /library:IEC "/name:Motor M" -variant:A /quiet"#)
                .unwrap();
        assert_eq!(id, "insert.symbol");
        assert_eq!(c.get("library"), Some("IEC"));
        assert_eq!(c.get("name"), Some("Motor M"));
        assert_eq!(c.get("variant"), Some("A"));
        assert_eq!(c.get("quiet"), Some(""));
        let line = c.command_line(&id);
        let (id2, c2) = parse_command_line(&line).unwrap();
        assert_eq!((id2, c2), (id, c));
        assert!(parse_command_line("  ").is_err());
        assert!(parse_command_line("/x:1").is_err());
        assert!(parse_command_line("a.b stray").is_err());
    }

    #[test]
    fn a_guard_disables_denied_actions_per_channel() {
        // ADR-0117: denied actions are disabled and refused, through the menus or the
        // command line separately.
        let mut r: ActionRegistry<Vec<&'static str>> = ActionRegistry::new();
        r.register(ActionDef::new("a.run", "Run", ""), |s, _| {
            s.push("ran");
            Ok(())
        });
        r.set_guard(|_, _, channel| channel != Some(Channel::CommandLine));
        let mut s = Vec::new();
        assert!(r.is_enabled(&s, "a.run"));
        r.execute(&mut s, "a.run", &mut ActionContext::new())
            .unwrap();
        assert!(matches!(
            r.execute_via(
                Channel::CommandLine,
                &mut s,
                "a.run",
                &mut ActionContext::new()
            ),
            Err(ActionError::Denied(_))
        ));
        r.set_guard(|_, _, _| false);
        assert!(!r.is_enabled(&s, "a.run"));
        assert!(!r.is_allowed(&s, "a.run"));
        assert_eq!(s, ["ran"]);
    }
}
