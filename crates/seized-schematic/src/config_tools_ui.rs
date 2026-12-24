//! The configurator's message log, searches, maintenance and analysis views (T11.16; spec
//! ECM-019, ECM-020, ECM-021, ECM-022, ECA-051, API-054): dock panels of the workbench over
//! `seized_core::config_search`, `config_maintenance`, `config_analysis` and `config_log`,
//! and navigating to a configuration object by its id from anywhere in the program.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui;
use seized_core::config_analysis::{self as ca, Relation};
use seized_core::config_component::{self as cc};
use seized_core::config_finder::Pattern;
use seized_core::config_formula::{Branch, Trace};
use seized_core::config_log::{Entry, Log, Severity};
use seized_core::config_maintenance::{self as mt, NameCheck, Problem, Targets};
use seized_core::config_model as cm;
use seized_core::config_search::{self as cs, FormulaHit};
use seized_core::object::{Document, ObjectId};

use crate::config_workbench_ui::no_model;
use crate::dock::{self, Tab};
use crate::state::AppState;

/// The component this module logs as (ECA-032).
const LOG_COMPONENT: &str = "ModelTools";

/// The file of the settings folder the message log is kept in.
const LOG_FILE: &str = "configurator-log.json";

type Ask = Box<dyn FnOnce(&mut AppState) -> Result<(), String>>;

/// What the search view runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Search {
    /// ECM-019: objects that can never be installed.
    #[default]
    Unused,
    /// ECM-019: formulas whose result is an error.
    Failed,
    /// ECM-019: formulas containing a text, with replace.
    Formula,
    /// ECM-019: disabler formulas containing a text.
    Disabler,
    /// ECM-019: files of resources, images and document notes.
    File,
    /// Classes and components of a type.
    ByType,
    /// ECM-022: values that are not possible.
    ProjectData,
    /// The model validation with the file-system name check (ECA-051).
    Model,
    /// ECM-020: native methods no loaded plug-in implements.
    NativeMethods,
}

impl Search {
    pub const ALL: [Search; 9] = [
        Search::Unused,
        Search::Failed,
        Search::Formula,
        Search::Disabler,
        Search::File,
        Search::ByType,
        Search::ProjectData,
        Search::Model,
        Search::NativeMethods,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Search::Unused => "Unused objects",
            Search::Failed => "Failed formula results",
            Search::Formula => "Formulas",
            Search::Disabler => "Disablers",
            Search::File => "Files",
            Search::ByType => "By type",
            Search::ProjectData => "Check project data",
            Search::Model => "Check model",
            Search::NativeMethods => "Check native methods",
        }
    }

    fn takes_text(self) -> bool {
        matches!(
            self,
            Search::Formula | Search::Disabler | Search::File | Search::ByType
        )
    }

    fn takes_scope(self) -> bool {
        matches!(
            self,
            Search::Failed | Search::Formula | Search::Disabler | Search::ProjectData
        )
    }

    fn takes_targets(self) -> bool {
        matches!(self, Search::Failed | Search::ProjectData)
    }
}

/// A row of the search view's results.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub id: ObjectId,
    pub name: String,
    pub absolute: String,
    pub installed: Option<bool>,
    pub severity: Option<Severity>,
    pub detail: String,
}

impl Found {
    fn of_row(r: cs::Row) -> Found {
        Found {
            id: r.id,
            name: r.name,
            absolute: r.absolute,
            installed: r.installed,
            severity: None,
            detail: if r.comment.is_empty() {
                r.detail
            } else {
                format!("{} ({})", r.detail, r.comment)
            },
        }
    }

    fn of_problem(doc: &Document, p: Problem) -> Found {
        Found {
            id: p.id,
            name: doc.get(p.id).map(cm::name).unwrap_or_default().to_string(),
            absolute: cm::absolute_name(doc, p.id),
            installed: None,
            severity: Some(p.severity),
            detail: p.text,
        }
    }

    fn of_hit(h: &FormulaHit) -> Found {
        Found {
            id: h.id,
            name: h.declaring.clone(),
            absolute: h.component.clone(),
            installed: None,
            severity: None,
            detail: h.formula.clone(),
        }
    }
}

/// A search as it was asked for: what a search running beside the window needs.
#[derive(Debug, Clone)]
struct Request {
    search: Search,
    pattern: Pattern,
    /// The type searched for, by name.
    ty: String,
    scope: Option<ObjectId>,
    targets: Targets,
    constraints: bool,
    level: NameCheck,
}

/// What a search found: its rows and, for the formula searches, the formulas.
type Results = (Vec<Found>, Vec<FormulaHit>);

impl Request {
    /// The search over `doc`; once `stop` says so it ends early, its results worthless.
    fn run(&self, doc: &Document, stop: &dyn Fn() -> bool) -> Results {
        let rows = |v: Vec<cs::Row>| v.into_iter().map(Found::of_row).collect();
        let problems = |v: Vec<Problem>| {
            v.into_iter()
                .map(|p| Found::of_problem(doc, p))
                .collect::<Vec<_>>()
        };
        let found = match self.search {
            Search::Unused => match cs::unused_objects(doc, stop) {
                Ok(v) => rows(v),
                // The model validation stopped the search: its errors are the result.
                Err(v) => problems(v),
            },
            Search::Failed => rows(cs::failed_formulas(doc, self.scope, self.targets, stop)),
            Search::Formula | Search::Disabler => {
                let only = self.search == Search::Disabler;
                let hits = cs::formulas(doc, self.scope, &self.pattern, only);
                return (hits.iter().map(Found::of_hit).collect(), hits);
            }
            Search::File => rows(cs::files(doc, &self.pattern)),
            Search::ByType => rows(cs::by_type(doc, &self.ty)),
            Search::ProjectData => problems(mt::check_project_data(
                doc,
                self.scope,
                self.targets,
                self.constraints,
                stop,
            )),
            Search::Model => problems(
                mt::validate(doc)
                    .into_iter()
                    .chain(mt::name_check(doc, self.level))
                    .collect(),
            ),
            // The plug-ins are the program's: it adds what it finds.
            Search::NativeMethods => Vec::new(),
        };
        (found, Vec::new())
    }
}

/// A search running beside the window (ECM-019: it can be cancelled, and then has no result).
#[derive(Debug)]
pub struct Running {
    request: Request,
    cancelled: Arc<AtomicBool>,
    results: Receiver<Results>,
}

/// The stack of a search's thread: formulas read parameters whose formulas read others, and
/// the main thread's stack is that large on Linux.
const SEARCH_STACK: usize = 8 * 1024 * 1024;

/// An evaluation shown in the formula inspector (ECM-021).
#[derive(Debug, Clone, PartialEq)]
pub struct Inspection {
    pub instance: ObjectId,
    pub parameter: String,
    pub trace: Trace,
    /// The nodes shown expanded.
    pub open: BTreeSet<usize>,
}

/// The state of the log, search and analysis views.
#[derive(Debug, Clone)]
pub struct Tools {
    pub search: Search,
    pub text: String,
    pub case_sensitive: bool,
    pub regex: bool,
    pub replace_with: String,
    /// Search the selected object only (ECM-019: workspace or selection).
    pub in_selected: bool,
    pub targets: Targets,
    /// ECM-022: also values breaking their validity formula.
    pub constraints: bool,
    pub results: Vec<Found>,
    pub hits: Vec<FormulaHit>,
    pub marked: Vec<bool>,
    /// The search under way.
    pub running: Option<Rc<Running>>,
    /// The formula inspector's parameter and its evaluation (ECM-021).
    pub inspect_parameter: String,
    pub inspection: Option<Inspection>,
    /// The log's severity filter (ECM-022) and the message last pointed at.
    pub log_filter: Vec<Severity>,
    pub log_status: String,
    /// Expand or collapse every action of the log once.
    pub log_open: Option<bool>,
}

impl Default for Tools {
    fn default() -> Self {
        Tools {
            search: Search::default(),
            text: String::new(),
            case_sensitive: false,
            regex: false,
            replace_with: String::new(),
            in_selected: false,
            targets: Targets::default(),
            constraints: false,
            results: Vec::new(),
            hits: Vec::new(),
            marked: Vec::new(),
            running: None,
            inspect_parameter: String::new(),
            inspection: None,
            log_filter: Severity::ALL.to_vec(),
            log_status: String::new(),
            log_open: None,
        }
    }
}

impl AppState {
    fn config_tools(&mut self) -> Result<&mut Tools, String> {
        self.config_workbench
            .as_mut()
            .map(|w| &mut w.tools)
            .ok_or_else(|| "The configurator is not open".to_string())
    }

    fn name_check_level(&self) -> NameCheck {
        NameCheck::of(&self.model_var(crate::config_workbench_ui::NAME_CHECK_VAR))
    }

    /// The search the search view is set to.
    fn config_search_request(&self) -> Result<Request, String> {
        let w = self
            .config_workbench
            .as_ref()
            .ok_or("The configurator is not open")?;
        let t = &w.tools;
        Ok(Request {
            search: t.search,
            pattern: Pattern::new(&t.text, t.case_sensitive, t.regex)?,
            ty: t.text.trim().to_string(),
            scope: if t.in_selected { w.selected } else { None },
            targets: t.targets,
            constraints: t.constraints,
            level: self.name_check_level(),
        })
    }

    /// Runs the search the search view is set to (ECM-019, ECM-022, ECA-051) and waits for
    /// it; the results replace the last ones, and the run is logged. Returns how many were
    /// found.
    pub fn run_config_search(&mut self) -> Result<usize, String> {
        let request = self.config_search_request()?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let results = request.run(doc, &|| false);
        self.finish_config_search(&request, results)
    }

    /// Starts the search the search view is set to beside the window, on the model as it is
    /// now; one still running is cancelled.
    pub fn start_config_search(&mut self) -> Result<(), String> {
        self.cancel_config_search()?;
        let request = self.config_search_request()?;
        let doc = self.config_doc().ok_or("Choose a model file")?.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let (send, results) = channel();
        let (asked, stop) = (request.clone(), Arc::clone(&cancelled));
        std::thread::Builder::new()
            .name("configurator-search".into())
            .stack_size(SEARCH_STACK)
            .spawn(move || {
                let found = asked.run(&doc, &|| stop.load(Ordering::Relaxed));
                // Nobody waits for a cancelled search.
                let _ = send.send(found);
            })
            .map_err(|e| e.to_string())?;
        self.config_tools()?.running = Some(Rc::new(Running {
            request,
            cancelled,
            results,
        }));
        Ok(())
    }

    /// Cancels the search under way: it ends without a result.
    pub fn cancel_config_search(&mut self) -> Result<(), String> {
        if let Some(r) = self.config_tools()?.running.take() {
            r.cancelled.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    /// Takes over the results of the search under way once it has them; whether it still
    /// runs.
    fn poll_config_search(&mut self) -> bool {
        let Some(r) = self
            .config_workbench
            .as_ref()
            .and_then(|w| w.tools.running.clone())
        else {
            return false;
        };
        let done = match r.results.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(found) => self.finish_config_search(&r.request, found).map(drop),
            Err(TryRecvError::Disconnected) => Err("The search failed".to_string()),
        };
        if let Some(w) = self.config_workbench.as_mut() {
            w.tools.running = None;
            w.message = done.err();
        }
        false
    }

    /// Shows what `request` found, with what only the program knows, and logs it.
    fn finish_config_search(
        &mut self,
        request: &Request,
        (mut results, hits): Results,
    ) -> Result<usize, String> {
        match request.search {
            Search::Model => results.extend(self.missing_resources()),
            Search::NativeMethods => results = self.unimplemented_methods(),
            _ => {}
        }
        let label = request.search.label();
        let n = results.len();
        let problems: Vec<(Severity, String, ObjectId)> = results
            .iter()
            .filter_map(|f| f.severity.map(|s| (s, f.detail.clone(), f.id)))
            .collect();
        let t = self.config_tools()?;
        t.marked = vec![false; n];
        t.results = results;
        t.hits = hits;
        self.log_config_action(&format!("{label}: {n} found"));
        // Check results go to the log too, each with its object (ECM-022).
        for (s, text, id) in problems {
            self.log_config(LOG_COMPONENT, s, &text, Some(id));
        }
        Ok(n)
    }

    /// The discipline components whose resource file is not there. A warning: generating says
    /// so again where it matters, and a model can come before its files.
    fn missing_resources(&self) -> Vec<Found> {
        let Some(doc) = self.config_doc() else {
            return Vec::new();
        };
        doc.of_class(cc::CLASS_CLASS)
            .filter_map(|c| {
                let path = c.text(seized_core::config_discipline::RESOURCE_KEY).trim();
                if path.is_empty() {
                    return None;
                }
                let detail = match self.resource_file(c.id, path) {
                    Ok(f) if f.exists() => return None,
                    Ok(f) => format!("{}: there is no such file", f.display()),
                    Err(e) => e,
                };
                Some(Found::of_problem(
                    doc,
                    Problem {
                        id: c.id,
                        severity: Severity::Warning,
                        text: detail,
                        at: None,
                    },
                ))
            })
            .collect()
    }

    /// Check native method contributions (ECM-020): the native methods that no loaded plug-in
    /// registers and that name no action of the program.
    fn unimplemented_methods(&self) -> Vec<Found> {
        use seized_core::config_method as cmeth;
        let Some(doc) = self.config_doc() else {
            return Vec::new();
        };
        doc.of_class(cmeth::METHOD_CLASS)
            .filter(|m| {
                cmeth::Language::of(m.text(cmeth::LANGUAGE_KEY)) == Some(cmeth::Language::Native)
            })
            .filter_map(|m| {
                let action = m.text(cmeth::NATIVE_KEY).trim();
                let text = match self.native_registration(doc, m) {
                    Some(Ok(_)) => return None,
                    Some(Err(e)) => e,
                    None if self.knows_action(action) => return None,
                    None if action.is_empty() => "No loaded plug-in implements it".to_string(),
                    None => format!("No loaded plug-in implements it, and there is no {action}"),
                };
                Some(Found::of_problem(
                    doc,
                    Problem {
                        id: m.id,
                        severity: Severity::Error,
                        text,
                        at: None,
                    },
                ))
            })
            .collect()
    }

    /// Maintain copy sources (ECM-020).
    pub fn maintain_config_copies(&mut self) -> Result<usize, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let changes = seized_core::config_project::maintain_copy_sources(doc);
        let n = changes.len();
        if n > 0 {
            self.config_commit("Maintain copy sources", changes)?;
        } else {
            self.log_config_action("Maintain copy sources");
        }
        Ok(n)
    }

    /// The message log of the last session (ECM-022). One that cannot be read is begun anew:
    /// it is a record, nothing depends on it.
    pub(crate) fn kept_config_log(&self) -> Log {
        Log {
            actions: std::fs::read_to_string(self.config.root.join(LOG_FILE))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default(),
            ..Log::default()
        }
    }

    /// Keeps the message log for the next session.
    pub(crate) fn keep_config_log(&self) {
        let Some(w) = &self.config_workbench else {
            return;
        };
        let path = self.config.root.join(LOG_FILE);
        let kept = serde_json::to_string(&w.log.actions)
            .map_err(|e| e.to_string())
            .and_then(|t| std::fs::write(&path, t).map_err(|e| e.to_string()));
        if let Err(e) = kept {
            eprintln!("{}: {e}", path.display());
        }
    }

    /// Removes the marked matches from the model (ECM-019 "remove selected match"), or every
    /// match when `all`; the removed rows leave the list.
    pub fn remove_config_found(&mut self, all: bool) -> Result<(), String> {
        let t = self.config_tools()?;
        let ids: Vec<ObjectId> = t
            .results
            .iter()
            .zip(t.marked.iter().chain(std::iter::repeat(&false)))
            .filter(|(_, m)| all || **m)
            .map(|(r, _)| r.id)
            .collect();
        if ids.is_empty() {
            return Err("Mark the matches to remove".into());
        }
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let changes = cs::remove_all(doc, &ids)?;
        self.config_commit("Remove matches", changes)?;
        let doc = self.config_doc().ok_or("Choose a model file")?.clone();
        let t = self.config_tools()?;
        let keep: Vec<bool> = t.results.iter().map(|r| doc.get(r.id).is_some()).collect();
        let mut k = keep.iter();
        t.results.retain(|_| *k.next().expect("one per row"));
        t.hits.retain(|h| doc.get(h.id).is_some());
        t.marked = vec![false; t.results.len()];
        Ok(())
    }

    /// Replaces the search text by the replacement in the found formulas (ECM-019), then
    /// searches again.
    pub fn replace_config_formulas(&mut self) -> Result<usize, String> {
        let t = self.config_tools()?;
        let pattern = Pattern::new(&t.text, t.case_sensitive, t.regex)?;
        let (hits, with) = (t.hits.clone(), t.replace_with.clone());
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let changes = cs::replace(doc, &hits, &pattern, &with)?;
        let n = changes.len();
        if n > 0 {
            self.config_commit("Replace in formulas", changes)?;
        }
        self.run_config_search()?;
        Ok(n)
    }

    /// Convert object names (ECM-020).
    pub fn convert_config_names(&mut self) -> Result<usize, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let changes = mt::convert_names(doc);
        let n = changes.len();
        if n == 0 {
            self.log_config_action("Convert object names");
            self.log_config(
                LOG_COMPONENT,
                Severity::Info,
                "Every name follows the name rule",
                None,
            );
            return Ok(0);
        }
        self.config_commit("Convert object names", changes)?;
        Ok(n)
    }

    /// Maintain absolute type names (ECM-020): repairs what it can and logs the rest.
    pub fn repair_config_type_names(&mut self) -> Result<usize, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (changes, left) = mt::repair_type_names(doc);
        let n = changes.len();
        if n > 0 {
            self.config_commit("Maintain absolute type names", changes)?;
        } else {
            self.log_config_action("Maintain absolute type names");
        }
        for p in left {
            self.log_config(LOG_COMPONENT, p.severity, &p.text, Some(p.id));
        }
        Ok(n)
    }

    /// Navigate to configuration object `id` (API-054; ECM-019's navigation and the result
    /// lists' Open): the workbench opens when it is not, the object is selected in the views
    /// and a class opens in its component editor. An id the model does not have is refused.
    pub fn navigate_config(&mut self, id: ObjectId) -> Result<(), String> {
        if self.config_workbench.is_none() {
            self.open_configurator()?;
        }
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let o = doc
            .get(id)
            .ok_or_else(|| format!("The configuration model has no object {id}"))?;
        let is_class = o.class == cc::CLASS_CLASS;
        self.select_config(id)?;
        if is_class {
            self.open_config_editor(id)?;
        }
        if !dock::contains(&self.dock, Tab::ConfigProperties) {
            dock::toggle_panel(&mut self.dock, &mut self.flyouts, Tab::ConfigProperties);
        }
        Ok(())
    }

    /// The formula inspector on parameter `name` of project component `instance` (ECM-021);
    /// the tree opens along the error path when there is one.
    pub fn inspect_config(&mut self, instance: ObjectId, name: &str) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        if !cc::has_parameter(doc, instance, name) {
            return Err(format!("There is no parameter {name}"));
        }
        let others = self
            .settings
            .bool(seized_core::config_prefs::INSPECT_BRANCHES_SETTING);
        let trace = ca::inspect(doc, instance, name, others);
        let open = trace.error_path().into_iter().collect();
        self.config_tools()?.inspection = Some(Inspection {
            instance,
            parameter: name.to_string(),
            trace,
            open,
        });
        Ok(())
    }
}

fn report(state: &mut AppState, asks: Vec<Ask>) {
    for a in asks {
        let r = a(state);
        if let Some(w) = state.config_workbench.as_mut() {
            w.message = r.err();
        }
    }
}

fn severity_color(ui: &egui::Ui, s: Severity) -> egui::Color32 {
    match s {
        Severity::Error => ui.visuals().error_fg_color,
        Severity::Warning => ui.visuals().warn_fg_color,
        Severity::Info | Severity::Other => ui.visuals().text_color(),
    }
}

fn severity_mark(s: Severity) -> &'static str {
    match s {
        Severity::Error => "⛔",
        Severity::Warning => "⚠",
        Severity::Info => "ℹ",
        Severity::Other => "•",
    }
}

fn entry_text(ui: &egui::Ui, e: &Entry) -> egui::RichText {
    let s = e.worst();
    let t = egui::RichText::new(format!("{} {}", severity_mark(s), e.text))
        .color(severity_color(ui, s));
    if e.unread() { t.strong() } else { t }
}

/// The message log (ECM-022): actions with their messages, unread ones bold; a message's
/// object in the status line, opened by a click.
pub fn log(state: &mut AppState, ui: &mut egui::Ui) {
    let mut asks: Vec<Ask> = Vec::new();
    let i = state.i18n.clone();
    let Some(w) = state.config_workbench.as_mut() else {
        ui.label(i.tr("Open the configurator first"));
        return;
    };
    let names: Option<&Document> = w.model.as_ref().map(|m| &m.session.doc);
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("Expand all")).clicked() {
            w.tools.log_open = Some(true);
        }
        if ui.button(i.tr("Collapse all")).clicked() {
            w.tools.log_open = Some(false);
        }
        if ui.button(i.tr("Mark all read")).clicked() {
            w.log.mark_all(true);
        }
        if ui.button(i.tr("Mark all unread")).clicked() {
            w.log.mark_all(false);
        }
        for s in Severity::ALL {
            let mut on = w.tools.log_filter.contains(&s);
            if ui.checkbox(&mut on, i.tr(s.label())).changed() {
                w.tools.log_filter.retain(|x| *x != s);
                if on {
                    w.tools.log_filter.push(s);
                }
            }
        }
    });
    let force = w.tools.log_open.take();
    let filter = w.tools.log_filter.clone();
    let mut clicked: Option<(usize, Option<usize>)> = None;
    // The status line shows the object of the message under the pointer (ECM-022).
    let mut pointed: Option<&Entry> = None;
    egui::ScrollArea::vertical()
        .max_height(ui.available_height() - 24.0)
        .show(ui, |ui| {
            for (k, a) in w.log.actions.iter().enumerate().rev() {
                if !a.shown(&filter) {
                    continue;
                }
                if a.children.is_empty() {
                    let r = ui.selectable_label(false, entry_text(ui, a));
                    if r.hovered() {
                        pointed = Some(a);
                    }
                    if r.clicked() {
                        clicked = Some((k, None));
                    }
                    continue;
                }
                let h = egui::CollapsingHeader::new(entry_text(ui, a))
                    .id_salt(("config_log_action", k, a.at))
                    .open(force)
                    .show(ui, |ui| {
                        for (c, m) in a.children.iter().enumerate() {
                            if !filter.contains(&m.severity) {
                                continue;
                            }
                            let r = ui.selectable_label(false, entry_text(ui, m));
                            if r.hovered() {
                                pointed = Some(m);
                            }
                            if r.clicked() {
                                clicked = Some((k, Some(c)));
                            }
                        }
                    });
                if h.header_response.clicked() {
                    clicked = Some((k, None));
                }
            }
        });
    if let Some(e) = pointed {
        w.tools.log_status = match (e.object, names) {
            (Some(id), Some(doc)) if doc.get(id).is_some() => cm::absolute_name(doc, id),
            _ => e.text.clone(),
        };
    }
    if let Some((k, c)) = clicked {
        let a = &mut w.log.actions[k];
        let e = match c {
            Some(c) => &mut a.children[c],
            None => a,
        };
        e.read = true;
        if let Some(id) = e.object {
            asks.push(Box::new(move |s: &mut AppState| s.navigate_config(id)));
        }
    }
    ui.separator();
    ui.label(&w.tools.log_status);
    report(state, asks);
}

/// The searches and the maintenance actions (ECM-019, ECM-020, ECM-022, ECA-051).
pub fn search(state: &mut AppState, ui: &mut egui::Ui) {
    let mut asks: Vec<Ask> = Vec::new();
    if no_model(state, ui) {
        return;
    }
    let running = state.poll_config_search();
    let i = state.i18n.clone();
    let w = state.config_workbench.as_mut().expect("checked");
    let t = &mut w.tools;
    ui.horizontal_wrapped(|ui| {
        let kl = ui.label(i.tr("Search"));
        egui::ComboBox::from_id_salt("config_search_kind")
            .selected_text(i.tr(t.search.label()))
            .show_ui(ui, |ui| {
                for s in Search::ALL {
                    ui.selectable_value(&mut t.search, s, i.tr(s.label()));
                }
            })
            .response
            .labelled_by(kl.id);
        if t.search.takes_text() {
            let label = if t.search == Search::ByType {
                "Type"
            } else {
                "Text"
            };
            let tl = ui.label(i.tr(label));
            ui.text_edit_singleline(&mut t.text).labelled_by(tl.id);
            if t.search != Search::ByType {
                ui.checkbox(&mut t.case_sensitive, i.tr("Case sensitive"));
                ui.checkbox(&mut t.regex, i.tr("Regular expression"));
            }
        }
        if t.search.takes_scope() {
            ui.checkbox(&mut t.in_selected, i.tr("Selected object only"));
        }
        if t.search.takes_targets() {
            ui.checkbox(&mut t.targets.parameters, i.tr("Parameters"));
            ui.checkbox(&mut t.targets.disablers, i.tr("Disablers"));
            ui.checkbox(&mut t.targets.extension_points, i.tr("Extension points"));
        }
        if t.search == Search::ProjectData {
            ui.checkbox(&mut t.constraints, i.tr("Check for constraint violation"));
        }
        if running {
            ui.spinner();
            if ui.button(i.tr("Cancel")).clicked() {
                asks.push(Box::new(AppState::cancel_config_search));
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        } else if ui.button(i.tr("Run")).clicked() {
            asks.push(Box::new(AppState::start_config_search));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr("Maintenance"));
        if ui.button(i.tr("Convert object names")).clicked() {
            asks.push(Box::new(|s: &mut AppState| {
                s.convert_config_names().map(drop)
            }));
        }
        if ui.button(i.tr("Maintain absolute type names")).clicked() {
            asks.push(Box::new(|s: &mut AppState| {
                s.repair_config_type_names().map(drop)
            }));
        }
        if ui.button(i.tr("Maintain copy sources")).clicked() {
            asks.push(Box::new(|s: &mut AppState| {
                s.maintain_config_copies().map(drop)
            }));
        }
    });
    t.marked.resize(t.results.len(), false);
    let mut open: Option<ObjectId> = None;
    egui::ScrollArea::vertical()
        .max_height(ui.available_height() - 40.0)
        .show(ui, |ui| {
            egui::Grid::new("config_search_rows")
                .striped(true)
                .show(ui, |ui| {
                    let heads: Vec<egui::Id> = ["Name", "Absolute name", "Installed", "Found"]
                        .iter()
                        .map(|h| ui.strong(i.tr(h)).id)
                        .collect();
                    ui.end_row();
                    for (r, m) in t.results.iter().zip(t.marked.iter_mut()) {
                        let c = ui.checkbox(m, r.name.as_str()).labelled_by(heads[0]);
                        // ECM-019: a double-click opens the object.
                        if c.double_clicked() {
                            open = Some(r.id);
                        }
                        if ui.link(&r.absolute).clicked() {
                            open = Some(r.id);
                        }
                        ui.label(match r.installed {
                            Some(true) => i.tr("Yes"),
                            Some(false) => i.tr("No"),
                            None => "",
                        });
                        match r.severity {
                            Some(s) => ui.colored_label(severity_color(ui, s), &r.detail),
                            None => ui.label(&r.detail),
                        };
                        ui.end_row();
                    }
                });
        });
    if let Some(id) = open {
        asks.push(Box::new(move |s: &mut AppState| s.navigate_config(id)));
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("Open")).clicked()
            && let Some(id) = t
                .results
                .iter()
                .zip(&t.marked)
                .find(|(_, m)| **m)
                .map(|(r, _)| r.id)
        {
            asks.push(Box::new(move |s: &mut AppState| s.navigate_config(id)));
        }
        if ui.button(i.tr("Remove selected match")).clicked() {
            asks.push(Box::new(|s: &mut AppState| s.remove_config_found(false)));
        }
        if ui.button(i.tr("Remove all matches")).clicked() {
            asks.push(Box::new(|s: &mut AppState| s.remove_config_found(true)));
        }
        if matches!(t.search, Search::Formula | Search::Disabler) {
            let rl = ui.label(i.tr("Replace with"));
            ui.text_edit_singleline(&mut t.replace_with)
                .labelled_by(rl.id);
            if ui.button(i.tr("Replace")).clicked() {
                asks.push(Box::new(|s: &mut AppState| {
                    s.replace_config_formulas().map(drop)
                }));
            }
        }
    });
    // ECM-019: Delete removes the marked matches.
    if ui.ui_contains_pointer() && ui.input(|x| x.key_pressed(egui::Key::Delete)) {
        asks.push(Box::new(|s: &mut AppState| s.remove_config_found(false)));
    }
    if let Some(m) = &w.message {
        ui.colored_label(ui.visuals().warn_fg_color, m);
    }
    report(state, asks);
}

/// One level of the relation tree below `id` (ECM-021); `path` holds the objects above it,
/// which are not expanded again.
fn relation_tree(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    id: ObjectId,
    path: &mut Vec<ObjectId>,
    open: &mut Option<ObjectId>,
) {
    path.push(id);
    for (r, x) in ca::relations(doc, id) {
        let text = format!(
            "{} {}: {}",
            relation_symbol(r),
            i.tr(r.label()),
            cm::absolute_name(doc, x)
        );
        if path.contains(&x) || path.len() > 8 {
            if ui.selectable_label(false, text).double_clicked() {
                *open = Some(x);
            }
            continue;
        }
        let h = egui::CollapsingHeader::new(text)
            .id_salt(("config_relation", path.clone(), x, r))
            .show(ui, |ui| relation_tree(ui, i, doc, x, path, open));
        if h.header_response.double_clicked() {
            *open = Some(x);
        }
    }
    path.pop();
}

/// The symbol shown before a related object (ECM-021: each relation its own).
fn relation_symbol(r: Relation) -> &'static str {
    match r {
        Relation::ComponentOf => "◎",
        Relation::Of => "■",
        Relation::SuperClass => "⬆",
        Relation::SubClass => "⬇",
        Relation::Implements | Relation::Extends => "◀",
        Relation::ImplementedBy | Relation::ExtendedBy => "▶",
        Relation::TypeFor => "☐",
        Relation::ParameterOf => "○",
        Relation::UsedFor => "⤴",
        Relation::Caller => "ƒ",
        Relation::Original => "■",
        Relation::Copy => "○",
    }
}

/// The components and classes in a formula's result, each once.
pub(crate) fn objects_in(d: &cc::Datum) -> Vec<ObjectId> {
    use cc::Datum;
    fn go(d: &Datum, out: &mut Vec<ObjectId>) {
        match d {
            Datum::Component(c) if !out.contains(c) => out.push(*c),
            Datum::List(l) | Datum::Set(l) | Datum::Bag(l) => l.iter().for_each(|x| go(x, out)),
            Datum::Pair(a, b) => {
                go(a, out);
                go(b, out);
            }
            Datum::Map(_, m) => {
                for (k, v) in m.iter() {
                    go(k, out);
                    go(v, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    go(d, &mut out);
    out
}

fn shown(doc: &Document, r: &Result<cc::Datum, String>) -> String {
    match r {
        Ok(d) => seized_core::config_formula::render(doc, d),
        Err(e) => format!("⛔ {e}"),
    }
}

fn millis(d: std::time::Duration) -> String {
    format!("{:.3} ms", d.as_secs_f64() * 1000.0)
}

/// The inspector's tree table, node `k` and the open nodes below it.
#[allow(clippy::too_many_arguments)]
fn trace_rows(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    insp: &mut Inspection,
    k: usize,
    depth: usize,
    max_depth: usize,
    toggled: &mut Option<usize>,
    named: &mut Option<Vec<ObjectId>>,
) {
    let n = &insp.trace.nodes[k];
    let open = insp.open.contains(&k);
    ui.horizontal(|ui| {
        ui.add_space(depth as f32 * 14.0);
        // ECA-028: below the maximum depth a node cannot be expanded.
        let expandable = seized_core::config_formula::Trace::expandable(depth, max_depth);
        if n.children.is_empty() || !expandable {
            ui.label("  ");
        } else if ui.small_button(if open { "⏷" } else { "⏵" }).clicked() {
            *toggled = Some(k);
        }
        ui.monospace(if n.branch == Branch::Taken {
            egui::RichText::new(&n.expr)
        } else {
            egui::RichText::new(&n.expr).weak()
        });
    });
    // ECA-028: what a condition leaves out is grey, whether evaluated or not.
    let result = shown(doc, &n.result);
    match &n.result {
        _ if n.branch == Branch::Skipped => ui.weak(i.tr("Not evaluated")),
        _ if n.branch == Branch::Other => ui.weak(result),
        Ok(d) => {
            // ECM-019: a result opens the objects in it, a collection all of them.
            let ids = objects_in(d);
            if ids.is_empty() {
                ui.label(result)
            } else {
                let r = ui
                    .link(result)
                    .on_hover_text(i.tr("Open what the result names"));
                if r.clicked() {
                    *named = Some(ids);
                }
                r
            }
        }
        Err(_) => ui.colored_label(ui.visuals().error_fg_color, result),
    };
    ui.label(millis(n.total));
    ui.label(millis(n.own));
    ui.end_row();
    if open {
        let children = n.children.clone();
        for c in children {
            trace_rows(ui, i, doc, insp, c, depth + 1, max_depth, toggled, named);
        }
    }
}

/// The analysis view (ECM-021): the selected object's relations as a tree, and for a project
/// component the formula inspector on one of its parameters.
pub fn analysis(state: &mut AppState, ui: &mut egui::Ui) {
    let mut asks: Vec<Ask> = Vec::new();
    if no_model(state, ui) {
        return;
    }
    let i = state.i18n.clone();
    // ECA-028: how deep the inspector's tree opens, from the preferences.
    let max_depth = usize::try_from(
        state
            .settings
            .int(seized_core::config_prefs::INSPECTOR_DEPTH_SETTING),
    )
    .unwrap_or(0);
    let w = state.config_workbench.as_mut().expect("checked");
    let doc = &w.model.as_ref().expect("checked").session.doc;
    let Some(id) = w.selected.filter(|id| doc.get(*id).is_some()) else {
        ui.label(i.tr("Nothing selected"));
        return;
    };
    let t = &mut w.tools;
    let mut open = None;
    egui::CollapsingHeader::new(format!(
        "{}: {}",
        i.tr("Relations"),
        cm::absolute_name(doc, id)
    ))
    .id_salt("config_relations")
    .default_open(true)
    .show(ui, |ui| {
        relation_tree(ui, &i, doc, id, &mut Vec::new(), &mut open)
    });
    if let Some(x) = open {
        asks.push(Box::new(move |s: &mut AppState| s.navigate_config(x)));
    }
    let o = doc.get(id).expect("checked");
    if o.class == cc::INSTANCE_CLASS {
        let names: Vec<String> = cc::class_named(doc, o.text(cc::OF_KEY))
            .map(|c| {
                cc::parameters(doc, c)
                    .iter()
                    .map(|p| cm::name(p).to_string())
                    .collect()
            })
            .unwrap_or_default();
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let pl = ui.label(i.tr("Formula inspector"));
            egui::ComboBox::from_id_salt("config_inspect_parameter")
                .selected_text(t.inspect_parameter.clone())
                .show_ui(ui, |ui| {
                    for n in &names {
                        ui.selectable_value(&mut t.inspect_parameter, n.clone(), n);
                    }
                })
                .response
                .labelled_by(pl.id);
            if ui.button(i.tr("Inspect")).clicked() {
                let n = t.inspect_parameter.clone();
                asks.push(Box::new(move |s: &mut AppState| s.inspect_config(id, &n)));
            }
        });
        if let Some(insp) = t.inspection.as_mut().filter(|x| x.instance == id) {
            ui.horizontal(|ui| {
                if ui.button(i.tr("Expand all")).clicked() {
                    insp.open = insp.trace.expand_all(max_depth).into_iter().collect();
                }
                if ui.button(i.tr("Expand error path")).clicked() {
                    insp.open = insp.trace.error_path().into_iter().collect();
                }
                if ui.button(i.tr("Collapse all")).clicked() {
                    insp.open.clear();
                }
            });
            let mut toggled = None;
            let mut named = None;
            egui::ScrollArea::both().show(ui, |ui| {
                egui::Grid::new("config_inspector")
                    .striped(true)
                    .show(ui, |ui| {
                        for h in ["Expression", "Result", "Execution time", "Calculation time"] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        if !insp.trace.nodes.is_empty() {
                            trace_rows(
                                ui,
                                &i,
                                doc,
                                insp,
                                0,
                                0,
                                max_depth,
                                &mut toggled,
                                &mut named,
                            );
                        }
                    });
            });
            if let Some(ids) = named {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.open_config_objects(&ids)
                }));
            }
            if let Some(k) = toggled
                && !insp.open.remove(&k)
            {
                insp.open.insert(k);
            }
        }
    }
    report(state, asks);
}

/// The navigation action (API-054).
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Channels, Param};
    const NAVIGATE: &[Param] = &[Param::required(
        "Id",
        "The configuration object's id, as the model shows it",
    )];
    r.register(
        ActionDef::new(
            "configurator.navigate",
            "Navigate to configuration object",
            "Open the configurator at a configuration object given by its id (API-054)",
        )
        .params(NAVIGATE)
        // An API action: called from scripts and the command line with an id, not placed on
        // the ribbon.
        .channels(Channels::new(true, true, false)),
        |s: &mut AppState, ctx| {
            let text = ctx.get("Id").unwrap_or_default();
            let id = ObjectId::parse(text)
                .ok_or_else(|| ActionError::InvalidArgument(format!("{text:?} is no object id")))?;
            s.navigate_config(id).map_err(ActionError::InvalidArgument)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use seized_core::action::{ActionContext, ActionError};
    use seized_core::config_component::Datum;
    use seized_core::config_model::AssemblyKind;
    use seized_core::value::Value;

    /// A workbench on a model file holding the tutorial's feeder libraries and a project with
    /// one feeder; returns the feeder.
    fn feeder(dir: &std::path::Path) -> (Checked, ObjectId) {
        let mut s = test_state(dir);
        s.settings
            .set(
                crate::config_workbench_ui::CONNECTION_SETTING,
                Value::Text(String::new()),
            )
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let cs = seized_core::config_examples::feeder(s.config_doc().unwrap()).unwrap();
        s.config_commit("Feeder example", cs).unwrap();
        let p = s
            .new_config_assembly(
                AssemblyKind::Project,
                "P",
                &[
                    seized_core::config_examples::ARCHITECTURE.into(),
                    seized_core::config_examples::MECHATRONIC.into(),
                ],
            )
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let class =
            seized_core::config_examples::class_name(s.config_doc().unwrap(), "Feeder").unwrap();
        let f1 = s.drop_config_class(root, &class).unwrap();
        (s, f1)
    }

    #[test]
    fn navigating_by_id_selects_the_object_and_a_missing_id_is_refused() {
        // API-054 AC: a missing or invalid id raises the base exception.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, f1) = feeder(tmp.path());
        let mut ctx = ActionContext::new();
        let r = s.run_action(None, "configurator.navigate", &mut ctx);
        assert!(matches!(r, Err(ActionError::InvalidArgument(_))), "{r:?}");
        let mut ctx = ActionContext::new().with("Id", "not-an-id");
        let r = s.run_action(None, "configurator.navigate", &mut ctx);
        assert!(matches!(r, Err(ActionError::InvalidArgument(_))), "{r:?}");
        let mut ctx = ActionContext::new().with("Id", ObjectId::new().to_string());
        let r = s.run_action(None, "configurator.navigate", &mut ctx);
        assert!(matches!(r, Err(ActionError::InvalidArgument(_))), "{r:?}");
        // From the schematic side, with the workbench closed: it opens on the object.
        s.save_model().unwrap();
        s.config_workbench = None;
        let mut ctx = ActionContext::new().with("Id", f1.to_string());
        s.run_action(None, "configurator.navigate", &mut ctx)
            .unwrap();
        assert_eq!(s.config_workbench.as_ref().unwrap().selected, Some(f1));
        // A class opens in its component editor.
        let class = cc::class_named(
            s.config_doc().unwrap(),
            s.config_doc().unwrap().get(f1).unwrap().text(cc::OF_KEY),
        )
        .unwrap()
        .id;
        let mut ctx = ActionContext::new().with("Id", class.to_string());
        s.run_action(None, "configurator.navigate", &mut ctx)
            .unwrap();
        assert!(dock::contains(&s.dock, Tab::ConfigEditor(class)));
    }

    #[test]
    fn the_log_keeps_the_retained_number_of_actions() {
        // ECM-022 AC through the settings: retention 100, 101 actions.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, f1) = feeder(tmp.path());
        s.settings
            .set(
                crate::config_workbench_ui::LOG_ACTIVITIES_SETTING,
                Value::Int(100),
            )
            .unwrap();
        let option = seized_core::config_examples::INSPECT_OPTION;
        for k in 0..101 {
            let v = if k % 2 == 0 { "true" } else { "false" };
            s.set_config_value(f1, option, v).unwrap();
        }
        let log = &s.config_workbench.as_ref().unwrap().log;
        assert_eq!(log.actions.len(), 100);
        assert!(log.actions.iter().all(|a| a.text == "Value"));
    }

    #[test]
    fn searches_maintenance_and_the_inspector_in_the_workbench() {
        // ECM-019, ECM-020, ECM-021, ECM-022, ECA-051 through the views' commands.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, f1) = feeder(tmp.path());
        // A formula that fails, found by the failed-formula search and in the log.
        let class = cc::class_named(
            s.config_doc().unwrap(),
            s.config_doc().unwrap().get(f1).unwrap().text(cc::OF_KEY),
        )
        .unwrap()
        .id;
        let (_, c) = cc::add_parameter(
            s.config_doc().unwrap(),
            class,
            "Ratio",
            "Integer",
            "",
            "=1 / 0",
        )
        .unwrap();
        s.config_commit("Parameter", vec![c]).unwrap();
        s.config_workbench.as_mut().unwrap().tools.search = Search::Failed;
        assert!(s.run_config_search().unwrap() >= 1);
        let t = &s.config_workbench.as_ref().unwrap().tools;
        assert!(
            t.results
                .iter()
                .any(|r| r.id == f1 && r.detail.starts_with("Ratio:"))
        );
        // The formula search with replace.
        {
            let t = &mut s.config_workbench.as_mut().unwrap().tools;
            t.search = Search::Formula;
            t.text = "1 / 0".into();
            t.replace_with = "4 / 2".into();
        }
        assert_eq!(s.run_config_search().unwrap(), 1);
        assert_eq!(s.replace_config_formulas().unwrap(), 1);
        assert_eq!(
            cc::value(s.config_doc().unwrap(), f1, "Ratio"),
            Ok(Datum::Int(2))
        );
        // The inspector on a failing formula opens along the error path.
        let (_, c) = cc::add_parameter(
            s.config_doc().unwrap(),
            class,
            "Broken",
            "Integer",
            "",
            "=$Ratio + 'x'",
        )
        .unwrap();
        s.config_commit("Parameter", vec![c]).unwrap();
        s.inspect_config(f1, "Broken").unwrap();
        let insp = s
            .config_workbench
            .as_ref()
            .unwrap()
            .tools
            .inspection
            .clone()
            .unwrap();
        assert_eq!(insp.open, insp.trace.error_path().into_iter().collect());
        assert!(s.inspect_config(f1, "Nothing").is_err());
        // Unused objects: a class nothing installs, removed from the list and the model.
        let lib = cm::assembly_of(s.config_doc().unwrap(), class).unwrap().id;
        let spare = s.new_config_class(lib, "Spare", cc::MECHATRONIC).unwrap();
        s.config_workbench.as_mut().unwrap().tools.search = Search::Unused;
        s.run_config_search().unwrap();
        let k = {
            let t = &s.config_workbench.as_ref().unwrap().tools;
            t.results
                .iter()
                .position(|r| r.id == spare)
                .expect("listed")
        };
        s.config_workbench.as_mut().unwrap().tools.marked[k] = true;
        s.remove_config_found(false).unwrap();
        assert!(s.config_doc().unwrap().get(spare).is_none());
        // Convert names and the model check with the name check at Error.
        let bad = s.new_config_class(lib, "Fine", cc::MECHATRONIC).unwrap();
        s.config_commit(
            "import",
            vec![seized_core::command::Change::set(
                bad,
                cm::NAME_KEY,
                Value::Text("a:b".into()),
            )],
        )
        .unwrap();
        assert_eq!(s.convert_config_names().unwrap(), 1);
        assert_eq!(cm::name(s.config_doc().unwrap().get(bad).unwrap()), "a_b");
        s.set_model_variable(crate::config_workbench_ui::NAME_CHECK_VAR, "error")
            .unwrap();
        s.config_workbench.as_mut().unwrap().tools.search = Search::Model;
        assert_eq!(s.run_config_search().unwrap(), 0, "a valid model");
        assert_eq!(s.repair_config_type_names().unwrap(), 0);
        // The project data check scoped to the selection.
        {
            let w = s.config_workbench.as_mut().unwrap();
            w.selected = Some(f1);
            w.tools.search = Search::ProjectData;
            w.tools.in_selected = true;
            w.tools.constraints = true;
        }
        s.run_config_search().unwrap();
    }

    #[test]
    fn a_search_runs_beside_the_window_and_a_cancelled_one_leaves_nothing() {
        // ECM-019: cancelable, without a partial result.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, f1) = feeder(tmp.path());
        let wait = |s: &mut Checked| {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while s.poll_config_search() {
                assert!(std::time::Instant::now() < end, "the search does not end");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        s.config_workbench.as_mut().unwrap().tools.search = Search::ByType;
        s.config_workbench.as_mut().unwrap().tools.text = cc::MECHATRONIC.into();
        s.start_config_search().unwrap();
        wait(&mut s);
        let found = |s: &Checked| s.config_workbench.as_ref().unwrap().tools.results.clone();
        assert!(found(&s).iter().any(|r| r.id == f1));
        let before = found(&s);
        s.config_workbench.as_mut().unwrap().tools.search = Search::Unused;
        s.start_config_search().unwrap();
        s.cancel_config_search().unwrap();
        assert!(!s.poll_config_search());
        assert_eq!(found(&s), before, "the results of the search before it");
        // ECM-020: a native method no plug-in implements, and one naming an action there is.
        use seized_core::config_method as cmeth;
        let doc = s.config_doc().unwrap();
        let lib = cm::assemblies(doc, AssemblyKind::Library)[0].id;
        let (cmd, c) = cmeth::add_command(doc, lib, "Greet").unwrap();
        s.config_commit("command", vec![c]).unwrap();
        let (m, c) = cmeth::add_method(
            s.config_doc().unwrap(),
            cmd,
            cmeth::EXECUTE,
            cmeth::Language::Native,
        )
        .unwrap();
        s.config_commit("method", vec![c]).unwrap();
        s.config_workbench.as_mut().unwrap().tools.search = Search::NativeMethods;
        assert_eq!(s.run_config_search(), Ok(1));
        assert_eq!(found(&s)[0].id, m);
        let native = seized_core::command::Change::set(
            m,
            cmeth::NATIVE_KEY,
            Value::Text("config.start_cache".into()),
        );
        s.config_commit("method", vec![native]).unwrap();
        assert_eq!(s.run_config_search(), Ok(0));
        // The model check names the resource files that are not there.
        let page = s
            .new_config_class(lib, "PageX", seized_core::config_discipline::PAGE)
            .unwrap();
        let c = seized_core::config_discipline::set_resource(page, "gone.sschpm");
        s.config_commit("resource", vec![c]).unwrap();
        s.config_workbench.as_mut().unwrap().tools.search = Search::Model;
        s.run_config_search().unwrap();
        assert!(
            found(&s)
                .iter()
                .any(|r| r.id == page && r.severity == Some(Severity::Warning))
        );
        // ECM-022: the log is there again in the next session.
        let actions = s.config_workbench.as_ref().unwrap().log.actions.clone();
        assert!(!actions.is_empty());
        s.keep_config_log();
        assert_eq!(s.kept_config_log().actions, actions);
        std::fs::write(s.config.root.join(LOG_FILE), "{").unwrap();
        assert!(s.kept_config_log().actions.is_empty());
    }

    #[test]
    fn formulas_reach_the_application_through_its_host() {
        // T11.23 AC in the workbench (ECF-025, ECF-026, ECF-037).
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, f1) = feeder(tmp.path());
        s.settings
            .set(
                crate::config_commands_ui::PROPERTIES_SETTING,
                Value::Text("orderno=996633\ntype = N36M45".into()),
            )
            .unwrap();
        let shown = |s: &mut Checked, f: &str| match s.evaluate_config_formula(f1, f) {
            Ok(d) => seized_core::config_formula::render(s.config_doc().unwrap(), &d),
            Err(e) => format!("error: {e}"),
        };
        assert_eq!(shown(&mut s, "=property('orderno')"), "996633");
        assert_eq!(shown(&mut s, "=property('type')"), "N36M45");
        let dir = shown(&mut s, "=getOutputDirectoryForProject('P', true)");
        assert!(dir.starts_with(&tmp.path().display().to_string()), "{dir}");
        assert!(std::path::Path::new(&dir).is_dir());
        assert_eq!(shown(&mut s, "=isUser('Administrator')"), "true");
        // A part of the open parts database by number and property key.
        let mut db =
            seized_store::parts_store::PartsDb::create(&tmp.path().join("p.spdb"), "P").unwrap();
        let (id, c) = seized_core::parts::new_part(&db.session.doc, db.root, "K1", "").unwrap();
        db.session.commit("part", vec![c]).unwrap();
        db.session
            .commit(
                "weight",
                vec![seized_core::command::Change::set(
                    id,
                    "part.weight",
                    Value::Dec(2.5),
                )],
            )
            .unwrap();
        s.parts = Some(db);
        assert_eq!(shown(&mut s, "=partQuery('K1', '', 'part.weight')"), "2.5");
        assert!(shown(&mut s, "=partQuery('K9', '', 'part.weight')").starts_with("error"));
    }

    #[test]
    fn the_views_render_with_every_field_labelled() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, f1) = feeder(tmp.path());
        s.config_workbench.as_mut().unwrap().selected = Some(f1);
        s.config_workbench.as_mut().unwrap().tools.search = Search::Formula;
        s.run_config_search().unwrap();
        s.inspect_config(f1, seized_core::config_examples::INSPECT_OPTION)
            .unwrap();
        s.config_workbench.as_mut().unwrap().tools.inspect_parameter =
            seized_core::config_examples::INSPECT_OPTION.into();
        let mut h = egui_kittest::Harness::<Checked>::builder()
            .with_size(egui::vec2(1100.0, 900.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut Checked| {
                    log(s, ui);
                    search(s, ui);
                    analysis(s, ui);
                },
                s,
            );
        h.run();
        use egui_kittest::kittest::Queryable;
        assert!(h.query_by_label("Expand error path").is_some());
        assert!(h.query_by_label("Remove all matches").is_some());
        assert!(h.query_by_label("Mark all read").is_some());
    }

    #[test]
    fn the_inspector_shows_the_branch_not_taken() {
        // ECA-028: evaluated, or "Not evaluated" with the preference off.
        use egui_kittest::kittest::Queryable as _;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, f1) = feeder(tmp.path());
        let doc = s.config_doc().unwrap();
        let class = cc::class_named(doc, doc.get(f1).unwrap().text(cc::OF_KEY))
            .unwrap()
            .id;
        let (_, c) =
            cc::add_parameter(doc, class, "Pick", "Integer", "", "=1 = 1 ? 2 : 3 + 40").unwrap();
        s.config_commit("Parameter", vec![c]).unwrap();
        s.config_workbench.as_mut().unwrap().selected = Some(f1);
        s.inspect_config(f1, "Pick").unwrap();
        let mut h = egui_kittest::Harness::<Checked>::builder()
            .with_size(egui::vec2(1100.0, 700.0))
            .build_ui_state(|ui: &mut egui::Ui, s: &mut Checked| analysis(s, ui), s);
        h.run();
        h.get_by_label("Expand all").click();
        h.run();
        assert!(h.query_by_label("Not evaluated").is_none());
        assert!(h.query_by_label("43").is_some());
        let s = h.state_mut();
        s.settings
            .set(
                seized_core::config_prefs::INSPECT_BRANCHES_SETTING,
                seized_core::value::Value::Bool(false),
            )
            .unwrap();
        s.inspect_config(f1, "Pick").unwrap();
        h.run();
        h.get_by_label("Expand all").click();
        h.run();
        assert!(h.query_by_label("Not evaluated").is_some());
        assert!(h.query_by_label("43").is_none());
    }
}
