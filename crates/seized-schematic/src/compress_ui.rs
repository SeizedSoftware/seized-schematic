//! Compress project (spec PRJ-040…043) and Clean up project (PRJ-044…046): one dialog
//! with the run's schemes, a tree of its rules, and the run reported as system messages.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui;
use seized_core::command::Change;
use seized_core::compress as cp;
use seized_core::object::{Document, Object};
use seized_core::props::class;
use seized_core::scheme::DEFAULT_SCHEME;
use seized_core::settings::Layer;
use seized_core::value::Value;
use seized_store::system_log::{Severity, modules};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// Which run the dialog prepares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Run {
    Compress,
    CleanUp,
}

impl Run {
    /// Its rules, in tree order.
    fn rules(self) -> Vec<cp::Rule> {
        match self {
            Run::Compress => cp::RULES
                .iter()
                .chain(cp::APP_RULES.iter())
                .copied()
                .collect(),
            Run::CleanUp => seized_core::cleanup::RULES.to_vec(),
        }
    }

    pub(crate) fn last_setting(self) -> &'static str {
        match self {
            Run::Compress => cp::LAST_SCHEME_SETTING,
            Run::CleanUp => seized_core::cleanup::LAST_SCHEME_SETTING,
        }
    }

    fn schemes(self, state: &mut AppState) -> &mut seized_core::scheme::SchemeSet {
        match self {
            Run::Compress => &mut state.compress_schemes,
            Run::CleanUp => &mut state.cleanup_schemes,
        }
    }
}

/// The Compress project or Clean up project dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct RulesDialog {
    pub run: Run,
    /// The projects selected in project management (PRJ-017); empty: the open project.
    pub projects: Vec<std::path::PathBuf>,
    pub scheme: String,
    /// The name typed for New, Copy and Import.
    pub name: String,
    /// The rules ticked, as the scheme stores them.
    pub values: BTreeMap<String, Value>,
    pub error: Option<String>,
}

/// What a run removed: per rule its label and count.
pub type Report = Vec<(&'static str, usize)>;

impl AppState {
    /// Opens the dialog of `run` on the scheme last used in the project.
    pub fn ask_rules(&mut self, run: Run) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let last = self.settings.text(run.last_setting());
        let set = run.schemes(self);
        let scheme = if set.get(&last).is_some() {
            last
        } else {
            DEFAULT_SCHEME.to_string()
        };
        let values = set
            .get(&scheme)
            .map(|s| s.values.clone())
            .unwrap_or_default();
        self.dialog = Some(Dialog::ProjectRules(RulesDialog {
            run,
            projects: Vec::new(),
            scheme,
            name: String::new(),
            values,
            error: None,
        }));
        Ok(())
    }

    /// The dialog of `run` for the projects selected in project management (PRJ-017).
    pub fn ask_rules_for(&mut self, run: Run, projects: Vec<std::path::PathBuf>) {
        let set = run.schemes(self);
        let values = set
            .get(DEFAULT_SCHEME)
            .map(|s| s.values.clone())
            .unwrap_or_default();
        self.dialog = Some(Dialog::ProjectRules(RulesDialog {
            run,
            projects,
            scheme: DEFAULT_SCHEME.to_string(),
            name: String::new(),
            values,
            error: None,
        }));
    }

    /// Carries out `run` on each of `projects` (PRJ-017: from project management), each
    /// opened for it unless it is open, then closed again.
    pub fn run_rules_on(
        &mut self,
        projects: &[std::path::PathBuf],
        run: Run,
        scheme: &str,
        values: &BTreeMap<String, Value>,
    ) -> Result<Report, String> {
        let mut all: Report = Vec::new();
        for p in projects {
            let report = self.with_project(p, |s| s.run_rules(run, scheme, values))?;
            for (l, n) in report {
                match all.iter_mut().find(|(x, _)| *x == l) {
                    Some((_, m)) => *m += n,
                    None => all.push((l, n)),
                }
            }
        }
        Ok(all)
    }

    /// Carries out `run` by `values`, the scheme `scheme` remembered for the project.
    pub fn run_rules(
        &mut self,
        run: Run,
        scheme: &str,
        values: &BTreeMap<String, Value>,
    ) -> Result<Report, String> {
        // PRJ-054: compressing and cleaning up need the project to themselves.
        self.lock_project()?;
        let report = self.carry_out(run, values)?;
        if self.settings.text(run.last_setting()) != scheme {
            self.set_setting(run.last_setting(), Value::Text(scheme.to_string()))?;
        }
        let head = self
            .i18n
            .tr(match run {
                Run::Compress => "Project compressed",
                Run::CleanUp => "Project cleaned up",
            })
            .to_string();
        let parent = self.log_message(modules::PROJECT, 1, Severity::Note, &head, None);
        for (l, n) in &report {
            let text = format!("{}: {n}", self.i18n.tr(l));
            self.log_message(modules::PROJECT, 2, Severity::Note, &text, parent);
        }
        let ticked = |key: &str| matches!(values.get(key), Some(Value::Bool(true)));
        if run == Run::Compress && ticked("reorganize.project") {
            // PRJ-012: last, for it frees the room of what the other rules removed.
            let path = self
                .project
                .as_ref()
                .ok_or("no project is open")?
                .path
                .clone();
            let text = self.reorganize_projects(&crate::project_data_ui::ReorganizeDialog {
                projects: vec![path],
                advanced: ticked(cp::ADVANCED_REORGANIZE),
                result: None,
            })?;
            self.log_message(modules::PROJECT, 2, Severity::Note, &text, parent);
        }
        Ok(report)
    }

    /// Whether a run may touch an object (PRJ-040, PRJ-044, PRJ-076): its page passes the
    /// scheme's filter and lies in the user's working section; an unplaced function passes
    /// the filter by its own identifiers. Data of the project as a whole always may.
    fn run_scope(
        &self,
        values: &BTreeMap<String, Value>,
    ) -> Result<impl Fn(&Document, &Object) -> bool + use<>, String> {
        let filter = match values.get(cp::FILTER_KEY).and_then(Value::as_text) {
            None | Some("") => None,
            Some(name) => {
                let s = self
                    .page_filter
                    .schemes
                    .get(name)
                    .ok_or_else(|| format!("There is no page filter scheme '{name}'"))?;
                Some(seized_core::filter::Filter::from_values(&s.values)?)
            }
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let pages = filter.as_ref().map(|f| {
            doc.of_class(class::PAGE)
                .filter(|p| self.page_passes(f, p))
                .map(|p| p.id)
                .collect::<BTreeSet<_>>()
        });
        let section = self.section_cache.clone();
        let fmt = self.display_format();
        Ok(move |doc: &Document, o: &Object| {
            let mut at = Some(o);
            while let Some(x) = at {
                if x.class == class::PAGE {
                    return [&pages, &section]
                        .iter()
                        .all(|s| s.as_ref().is_none_or(|s| s.contains(&x.id)));
                }
                at = x.parent.and_then(|p| doc.get(p));
            }
            match &filter {
                Some(f) if o.class == seized_core::function::CLASS => {
                    f.matches(&seized_core::filter::function_object(o), &fmt)
                }
                _ => true,
            }
        })
    }

    /// The changes a run of the document's rules makes, and what each did.
    fn document_run(
        &self,
        run: Run,
        values: &BTreeMap<String, Value>,
    ) -> Result<(Vec<Change>, Vec<cp::Done>), String> {
        let ticked = cp::ticked(values);
        let scope = self.run_scope(values)?;
        let languages = seized_core::translation::list(
            &self
                .settings
                .text(seized_core::translation::LANGUAGES_SETTING),
        );
        let texts: Vec<String> = self
            .settings
            .layer_values(Layer::Project)
            .into_values()
            .filter_map(|v| v.as_text().map(str::to_string))
            .collect();
        let ctx = cp::Context {
            completion: &self.completion(),
            connections: &seized_core::connection::Options::from_settings(&self.settings),
            translation_languages: &languages,
            pages: &self.page_structure,
            settings: &texts,
            determination: &seized_core::plc_exchange::Determination::from_settings(&self.settings),
            scope: &scope,
        };
        let p = self.project.as_ref().ok_or("no project is open")?;
        match run {
            Run::Compress => Ok(cp::compress(&p.session.doc, &ticked, &ctx)),
            Run::CleanUp => seized_core::cleanup::clean_up(&p.session.doc, p.root, &ticked, &ctx),
        }
    }

    /// Compresses or cleans up the open project by `values` (PRJ-040…046): the document's
    /// rules as one step, then what lies outside it.
    fn carry_out(&mut self, run: Run, values: &BTreeMap<String, Value>) -> Result<Report, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let (changes, done) = self.document_run(run, values)?;
        let label = self
            .i18n
            .tr(match run {
                Run::Compress => "Compress project",
                Run::CleanUp => "Clean up project",
            })
            .to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        if !changes.is_empty() {
            p.session
                .commit_system(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        let mut report: Report = done.iter().map(|d| (d.rule.label, d.count)).collect();
        if run == Run::Compress {
            for r in cp::APP_RULES
                .iter()
                .filter(|r| !r.key.starts_with("reorganize."))
            {
                if matches!(values.get(r.key), Some(Value::Bool(true))) {
                    report.push((r.label, self.compress_outside(r.key)?));
                }
            }
        }
        Ok(report)
    }

    /// Carries out the compression rule `key` on what the document does not hold.
    fn compress_outside(&mut self, key: &str) -> Result<usize, String> {
        match key {
            "general.stored_files" => {
                let p = self.project.as_ref().ok_or("no project is open")?;
                let files = seized_store::referenced::unused_stored(&p.path, &p.session.doc);
                let mut n = 0;
                for f in files {
                    if std::fs::remove_file(&f).is_ok() {
                        n += 1;
                    }
                }
                Ok(n)
            }
            "general.filters" => self.remove_project_filters(),
            "general.search_results" => {
                self.results.selected.clear();
                self.results.cursor = None;
                Ok(std::mem::take(&mut self.results.hits).len())
            }
            _ => Ok(0),
        }
    }

    /// Deletes the project's own navigator filter schemes (PRJ-041, UI-023). Returns how
    /// many went.
    fn remove_project_filters(&mut self) -> Result<usize, String> {
        let mut sets: Vec<seized_core::scheme::SchemeSet> = vec![
            self.page_filter.schemes.clone(),
            self.identifier_filter.schemes.clone(),
            self.function_filter.schemes.clone(),
        ];
        sets.extend(self.nav_filters.values().map(|c| c.schemes.clone()));
        let mut n = 0;
        for set in &mut sets {
            let own: Vec<String> = set
                .iter()
                .filter(|s| s.origin == seized_core::scheme::SchemeOrigin::Project)
                .map(|s| s.name.clone())
                .collect();
            for name in &own {
                set.delete(name).map_err(|e| e.to_string())?;
            }
            if !own.is_empty() {
                n += own.len();
                self.save_scheme_set(set)?;
            }
        }
        let [pages, identifiers, functions, rest @ ..] = sets.as_slice() else {
            return Ok(n);
        };
        self.page_filter.schemes = pages.clone();
        self.identifier_filter.schemes = identifiers.clone();
        self.function_filter.schemes = functions.clone();
        for (c, s) in self.nav_filters.values_mut().zip(rest) {
            c.schemes = s.clone();
        }
        Ok(n)
    }
}

/// The Compress project or Clean up project dialog; returns true when it closes.
pub fn ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut RulesDialog) -> bool {
    let set = d.run.schemes(state).clone();
    let cmd = crate::widgets::scheme_bar(ui, i, "project_rule_schemes", &set, &d.scheme);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
    });
    if let Some(cmd) = cmd {
        let config_root = state.config.root.clone();
        let values = d.values.clone();
        match crate::widgets::run_scheme_cmd(
            cmd,
            crate::widgets::SchemeTarget {
                set: d.run.schemes(state),
                selected: &d.scheme,
                origin: seized_core::scheme::SchemeOrigin::User,
                config_root: &config_root,
            },
            &mut d.name,
            || values,
            i,
        ) {
            Ok(out) => {
                if out.changed {
                    let set = d.run.schemes(state).clone();
                    if let Err(e) = state.save_scheme_set(&set) {
                        d.error = Some(e);
                    }
                }
                if let Some(n) = out.selected
                    && let Some(s) = d.run.schemes(state).get(&n)
                {
                    d.values = s.values.clone();
                    d.scheme = n;
                }
            }
            Err(e) => d.error = Some(e),
        }
    }
    // PRJ-040, PRJ-044: a page filter scheme limits the run.
    let mut filter = d
        .values
        .get(cp::FILTER_KEY)
        .and_then(Value::as_text)
        .unwrap_or("")
        .to_string();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Filter"));
        let none = i.tr("Not activated");
        let shown = if filter.is_empty() { none } else { &filter };
        let before = filter.clone();
        egui::ComboBox::from_id_salt("project_rule_filter")
            .selected_text(shown.to_string())
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut filter, String::new(), none);
                for name in state.page_filter.schemes.names() {
                    ui.selectable_value(&mut filter, name.to_string(), name);
                }
            })
            .response
            .labelled_by(l.id);
        if filter != before {
            d.values
                .insert(cp::FILTER_KEY.into(), Value::Text(filter.clone()));
        }
    });
    ui.separator();
    ui.strong(i.tr(match d.run {
        Run::Compress => "Data to be compressed",
        Run::CleanUp => "Extent",
    }));
    let rules = d.run.rules();
    let mut groups: Vec<&str> = Vec::new();
    for r in &rules {
        if !groups.contains(&r.group) {
            groups.push(r.group);
        }
    }
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .show(ui, |ui| {
            for g in groups {
                let members: Vec<&cp::Rule> = rules.iter().filter(|r| r.group == g).collect();
                let on =
                    |d: &RulesDialog, k: &str| matches!(d.values.get(k), Some(Value::Bool(true)));
                // PRJ-040: the advanced mode is ticked by itself.
                let with_node = |r: &&&cp::Rule| r.key != cp::ADVANCED_REORGANIZE;
                let mut all = members.iter().filter(with_node).all(|r| on(d, r.key));
                ui.horizontal(|ui| {
                    // Ticking a node ticks its children (PRJ-040).
                    if ui.checkbox(&mut all, "").changed() {
                        for r in members.iter().filter(with_node) {
                            d.values.insert(r.key.into(), Value::Bool(all));
                        }
                    }
                    egui::CollapsingHeader::new(i.tr(g))
                        .id_salt(("compress", g))
                        .default_open(true)
                        .show(ui, |ui| {
                            for r in &members {
                                let mut v = on(d, r.key);
                                if ui.checkbox(&mut v, i.tr(r.label)).changed() {
                                    d.values.insert(r.key.into(), Value::Bool(v));
                                }
                            }
                        });
                });
            }
        });
    crate::backstage::show_error(ui, &d.error);
    let button = match d.run {
        Run::Compress => "Compress",
        Run::CleanUp => "Clean up",
    };
    match crate::app::ok_cancel(ui, i, button) {
        Some(true) => match if d.projects.is_empty() {
            state.run_rules(d.run, &d.scheme, &d.values)
        } else {
            let projects = d.projects.clone();
            state.run_rules_on(&projects, d.run, &d.scheme, &d.values)
        } {
            Ok(report) => {
                let total: usize = report.iter().map(|(_, n)| n).sum();
                state.status = format!("{} {total}", i.tr("Objects removed or changed:"));
                true
            }
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;

    #[test]
    fn compressing_removes_empty_layers_and_reports_it() {
        // PRJ-040 AC: ticking "unused layers" removes the layers with no data and reports
        // it as a system message.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let root = s.project.as_ref().unwrap().root;
        let layers = seized_core::layers::Layers::of(&s.session().unwrap().doc);
        let from = layers.get(seized_core::layers::GRAPHICS).unwrap().clone();
        let (_, c) = seized_core::layers::create(&layers, root, &from);
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("layer", c)
            .unwrap();
        let user_layers = |s: &AppState| {
            seized_core::layers::Layers::of(&s.session().unwrap().doc)
                .iter()
                .filter(|l| !l.standard)
                .count()
        };
        assert_eq!(user_layers(&s), 1);
        reg.execute(&mut s, "tools.compress", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::ProjectRules(mut d)) = s.dialog.take() else {
            panic!()
        };
        assert_eq!(d.run, Run::Compress);
        d.values.insert("general.layers".into(), Value::Bool(true));
        let report = s.run_rules(d.run, &d.scheme, &d.values).unwrap();
        assert_eq!(report, [("Unused layers", 1)]);
        assert_eq!(user_layers(&s), 0);
        assert_eq!(s.settings.text(cp::LAST_SCHEME_SETTING), DEFAULT_SCHEME);
        let log = s.system_log.as_ref().expect("the log opened");
        let texts: Vec<String> = log
            .entries(None)
            .unwrap()
            .into_iter()
            .map(|e| e.text)
            .collect();
        assert!(texts.iter().any(|t| t == "Unused layers: 1"), "{texts:?}");
    }

    #[test]
    fn clean_up_adds_a_missing_strip_definition() {
        // PRJ-045 AC: a strip whose definition was deleted gets an unplaced one again;
        // PRJ-044 AC: ticking only "Plugs" changes no terminal data.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        let ids = crate::strip_ui::tests::strip(&mut s, tmp.path(), 2);
        let strips = |s: &AppState| {
            seized_core::terminal::strips(&s.session().unwrap().doc, &s.completion())
        };
        assert!(strips(&s)[0].definition.is_none());
        reg.execute(&mut s, "tools.clean_up", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::ProjectRules(mut d)) = s.dialog.take() else {
            panic!()
        };
        assert_eq!(d.run, Run::CleanUp);
        d.values
            .insert("plugs.missing_definitions".into(), Value::Bool(true));
        let before = s.session().unwrap().doc.revision();
        s.run_rules(d.run, &d.scheme, &d.values).unwrap();
        assert_eq!(
            s.session().unwrap().doc.revision(),
            before,
            "no terminal data changed"
        );
        d.values.insert(
            "terminals.missing_strip_definitions".into(),
            Value::Bool(true),
        );
        let report = s.run_rules(d.run, &d.scheme, &d.values).unwrap();
        assert!(report.contains(&("Add missing terminal strip definitions", 1)));
        let def = strips(&s)[0].definition.expect("a definition");
        let doc = &s.session().unwrap().doc;
        assert!(!seized_core::function::Function(doc.get(def).unwrap()).is_placed(doc));
        assert!(ids.iter().all(|id| doc.get(*id).is_some()));
    }
}
