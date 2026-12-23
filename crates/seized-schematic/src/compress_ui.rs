//! Compress project (spec PRJ-040…043) and Clean up project (PRJ-044, PRJ-045): one dialog
//! with the run's schemes, a tree of its rules, and the run reported as system messages.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::compress as cp;
use seized_core::scheme::DEFAULT_SCHEME;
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
        let report = match run {
            Run::Compress => self.compress_project(values)?,
            Run::CleanUp => self.clean_up_project(values)?,
        };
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
        Ok(report)
    }

    /// Cleans up the project by `values` (PRJ-044, PRJ-045) as one step.
    fn clean_up_project(&mut self, values: &BTreeMap<String, Value>) -> Result<Report, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let completion = self.completion();
        let label = self.i18n.tr("Clean up project").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let (changes, done) = seized_core::cleanup::clean_up(
            &p.session.doc,
            p.root,
            &cp::ticked(values),
            &completion,
        )?;
        if !changes.is_empty() {
            p.session
                .commit_system(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(done.iter().map(|d| (d.rule.label, d.count)).collect())
    }

    /// Compresses the project by `values` (PRJ-040): the document's rules as one step, then
    /// the stored files and filter schemes nothing uses.
    fn compress_project(&mut self, values: &BTreeMap<String, Value>) -> Result<Report, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let ticked = cp::ticked(values);
        let completion = self.completion();
        let connections = seized_core::connection::Options::from_settings(&self.settings);
        let languages = seized_core::translation::list(
            &self
                .settings
                .text(seized_core::translation::LANGUAGES_SETTING),
        );
        let label = self.i18n.tr("Compress project").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let (changes, done) = cp::compress(
            &p.session.doc,
            &ticked,
            &cp::Context {
                completion: &completion,
                connections: &connections,
                translation_languages: &languages,
            },
        );
        if !changes.is_empty() {
            p.session
                .commit_system(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        let mut report: Report = done.iter().map(|d| (d.rule.label, d.count)).collect();
        if ticked.contains("general.stored_files") {
            let p = self.project.as_ref().ok_or("no project is open")?;
            let files = seized_store::referenced::unused_stored(&p.path, &p.session.doc);
            let mut n = 0;
            for f in files {
                if std::fs::remove_file(&f).is_ok() {
                    n += 1;
                }
            }
            report.push((cp::APP_RULES[0].label, n));
        }
        if ticked.contains("general.filters") {
            report.push((cp::APP_RULES[1].label, self.remove_project_filters()?));
        }
        Ok(report)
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
                let mut all = members.iter().all(|r| on(d, r.key));
                ui.horizontal(|ui| {
                    // Ticking a node ticks its children (PRJ-040).
                    if ui.checkbox(&mut all, "").changed() {
                        for r in &members {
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
