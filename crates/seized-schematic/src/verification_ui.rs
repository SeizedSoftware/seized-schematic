//! Project verification (spec PRJ-066…068): the Verify project dialog, the verification of
//! the current (incoming) project against a comparison project, and the results dialog.
//! Details go to message management in the incoming project.

use std::path::Path;

use eframe::egui;
use seized_core::check::{self, Category, numbers};
use seized_core::compare as cm;
use seized_core::format::Choice;
use seized_core::object::Object;
use seized_core::scheme::{DEFAULT_SCHEME, SchemeOrigin};
use seized_core::settings::Layer;
use seized_core::verification::{self as vf, Part, Row, Status};
use seized_store::ProjectDb;
use seized_store::project_file::{self, OpenMode};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The Verify project dialog (PRJ-067).
#[derive(Debug, Clone, PartialEq)]
pub struct VerifyDialog {
    pub comparison: String,
    pub settings: bool,
    pub settings_scheme: String,
    pub properties: bool,
    pub properties_scheme: String,
    pub checks: bool,
    pub check_scheme: String,
    pub structures: bool,
    pub layers: bool,
    pub new_layers: bool,
    pub stop_first: bool,
    /// The settings comparison scheme's compared paths as edited (the tree, PRJ-068).
    pub compared: Vec<String>,
    /// The name typed for New, Copy and Import of a settings comparison scheme.
    pub name: String,
    pub error: Option<String>,
}

/// The results dialog (PRJ-068).
#[derive(Debug, Clone, PartialEq)]
pub struct ResultsDialog {
    pub rows: Vec<Row>,
    pub selected: Option<usize>,
}

impl AppState {
    /// The Verify project dialog for the current project, the incoming one.
    pub fn verify_dialog(&self) -> VerifyDialog {
        let compared = self
            .verification_schemes
            .get(DEFAULT_SCHEME)
            .map(|s| vf::compared_paths(&s.values))
            .unwrap_or_default();
        VerifyDialog {
            comparison: String::new(),
            settings: true,
            settings_scheme: DEFAULT_SCHEME.into(),
            properties: true,
            properties_scheme: DEFAULT_SCHEME.into(),
            checks: true,
            check_scheme: self.settings.text(check::SCHEME_SETTING).to_string(),
            structures: true,
            layers: true,
            new_layers: false,
            stop_first: false,
            compared,
            name: String::new(),
            error: None,
        }
    }

    /// Verifies the current project against `d.comparison` (PRJ-066): the chosen
    /// comparisons and the check run, in the results' order, stopping after the first that
    /// finds a difference with `d.stop_first`. Differences are stored as messages in the
    /// project, in one step after the check run's.
    pub fn verify_project(&mut self, d: &VerifyDialog) -> Result<Vec<Row>, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        if d.comparison.trim().is_empty() {
            return Err("Choose the comparison project".into());
        }
        let comparison = project_file::open(
            Path::new(d.comparison.trim()),
            OpenMode::ReadOnly,
            self.env.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        let theirs_layer = seized_store::settings_store::read_project_layer(
            &ProjectDb::open(&comparison.db_path(), true).map_err(|e| e.to_string())?,
        );
        let ours_layer = self.settings.layer_values(Layer::Project);
        let (root, mut messages) = (
            self.project.as_ref().ok_or("no project is open")?.root,
            Vec::<Object>::new(),
        );
        let raise = |number, args: &[String], object, page| {
            check::raised_message(
                root,
                "Project verification",
                number,
                Category::Warning,
                args,
                object,
                page,
            )
        };
        let mut rows = Vec::new();
        let mut stopped = false;
        let skipped = |part, chosen: bool| Row {
            part,
            status: Status::NotCompleted,
            description: if chosen {
                "Not run: the verification stopped at the first difference".into()
            } else {
                "Not chosen".into()
            },
        };
        // Settings (PRJ-066: project settings unchanged).
        if d.settings && !stopped {
            let diffs = vf::setting_diffs(
                self.settings.registry.iter(),
                &d.compared,
                &theirs_layer,
                &ours_layer,
            );
            for s in &diffs {
                messages.push(raise(
                    numbers::VERIFY_SETTING,
                    &[s.path.clone(), s.comparison.clone(), s.incoming.clone()],
                    None,
                    None,
                ));
            }
            finish(
                &mut rows,
                &mut stopped,
                d.stop_first,
                Part::Settings,
                diffs.len(),
                format!(
                    "{} setting(s) differ (scheme {})",
                    diffs.len(),
                    d.settings_scheme
                ),
            );
        } else {
            rows.push(skipped(Part::Settings, d.settings));
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        // Properties (PRJ-066: project data properties unchanged).
        if d.properties && !stopped {
            let scheme = self
                .comparison_schemes
                .get(&d.properties_scheme)
                .map(|s| cm::Scheme::from_values(&s.values))
                .unwrap_or_default();
            let diffs = cm::compare(
                doc,
                &comparison.session.doc,
                &scheme,
                &cm::Replacements::default(),
                cm::Matching::Id,
            );
            for f in &diffs {
                let what = match f.kind {
                    cm::Kind::Changed => format!(
                        "{} is {} in the comparison project, {} here",
                        f.key,
                        f.old
                            .as_ref()
                            .map(seized_core::settings::value_text)
                            .unwrap_or_default(),
                        f.new
                            .as_ref()
                            .map(seized_core::settings::value_text)
                            .unwrap_or_default()
                    ),
                    cm::Kind::New => "new".into(),
                    cm::Kind::Deleted => "deleted".into(),
                };
                let object = (f.kind != cm::Kind::Deleted).then_some(f.object);
                messages.push(raise(
                    numbers::VERIFY_PROPERTY,
                    &[f.class.clone(), f.object.to_string(), what],
                    object,
                    f.page,
                ));
            }
            finish(
                &mut rows,
                &mut stopped,
                d.stop_first,
                Part::Properties,
                diffs.len(),
                format!(
                    "{} difference(s) (scheme {})",
                    diffs.len(),
                    d.properties_scheme
                ),
            );
        } else {
            rows.push(skipped(Part::Properties, d.properties));
        }
        // Project structures: the structure settings and the structure identifiers.
        if d.structures && !stopped {
            let mut found: Vec<String> = vf::setting_diffs(
                self.settings.registry.iter(),
                &[crate::state::STRUCTURE_SETTINGS
                    .trim_end_matches('.')
                    .to_string()],
                &theirs_layer,
                &ours_layer,
            )
            .into_iter()
            .map(|s| {
                format!(
                    "{} is {} in the comparison project, {} here",
                    s.path, s.comparison, s.incoming
                )
            })
            .collect();
            found.extend(vf::identifier_diffs(&comparison.session.doc, doc));
            for f in &found {
                messages.push(raise(
                    numbers::VERIFY_STRUCTURE,
                    std::slice::from_ref(f),
                    None,
                    None,
                ));
            }
            finish(
                &mut rows,
                &mut stopped,
                d.stop_first,
                Part::Structures,
                found.len(),
                format!("{} difference(s)", found.len()),
            );
        } else {
            rows.push(skipped(Part::Structures, d.structures));
        }
        // Layers, with the new ones on request.
        if d.layers && !stopped {
            let diffs = vf::layer_diffs(
                &seized_core::layers::Layers::of(&comparison.session.doc),
                &seized_core::layers::Layers::of(doc),
                d.new_layers,
            );
            for (layer, what) in &diffs {
                messages.push(raise(
                    numbers::VERIFY_LAYER,
                    &[layer.clone(), what.clone()],
                    None,
                    None,
                ));
            }
            finish(
                &mut rows,
                &mut stopped,
                d.stop_first,
                Part::Layers,
                diffs.len(),
                format!("{} layer(s) differ", diffs.len()),
            );
        } else {
            rows.push(skipped(Part::Layers, d.layers));
        }
        drop(comparison);
        // The check run (PRJ-066: free of errors) stores its own messages first.
        if d.checks && !stopped {
            let n = self.run_check(&d.check_scheme, true)?;
            rows.push(Row {
                part: Part::Checks,
                status: if n == 0 {
                    Status::Correct
                } else {
                    Status::Warning
                },
                description: format!("{n} message(s) (check scheme {})", d.check_scheme),
            });
        } else {
            rows.push(skipped(Part::Checks, d.checks));
        }
        if !messages.is_empty() {
            let label = self.i18n.tr("Verify project").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit_system(
                    &label,
                    messages
                        .into_iter()
                        .map(seized_core::command::Change::Insert)
                        .collect(),
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(rows)
    }
}

/// Adds the row of a part that ran and found `found` differences; with `stop_first` a
/// difference stops the parts after it.
fn finish(
    rows: &mut Vec<Row>,
    stopped: &mut bool,
    stop_first: bool,
    part: Part,
    found: usize,
    what: String,
) {
    rows.push(Row {
        part,
        status: if found == 0 {
            Status::Correct
        } else {
            Status::Warning
        },
        description: what,
    });
    if found > 0 && stop_first {
        *stopped = true;
    }
}

/// The project settings, grouped by their module (`project.check`), for the tree.
fn setting_groups(state: &AppState) -> Vec<(String, Vec<&'static str>)> {
    let mut groups: Vec<(String, Vec<&'static str>)> = Vec::new();
    for d in state
        .settings
        .registry
        .iter()
        .filter(|d| d.layer == Layer::Project)
    {
        let group = d.path.splitn(3, '.').take(2).collect::<Vec<_>>().join(".");
        match groups.iter_mut().find(|(g, _)| *g == group) {
            Some((_, v)) => v.push(d.path),
            None => groups.push((group, vec![d.path])),
        }
    }
    groups.sort_by(|a, b| a.0.cmp(&b.0));
    groups
}

/// The Verify project dialog; true when it closes.
pub fn verify_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut VerifyDialog) -> bool {
    egui::Grid::new("verify_project")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Comparison project"));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut d.comparison).labelled_by(l.id);
                if ui.button(i.tr("Browse…")).clicked()
                    && let Some(f) = state.picker.pick_project(&state.projects_dir)
                {
                    d.comparison = f.display().to_string();
                }
            });
            ui.end_row();
            let combo = |ui: &mut egui::Ui, id: &str, names: Vec<String>, value: &mut String| {
                egui::ComboBox::from_id_salt(id)
                    .selected_text(value.as_str())
                    .show_ui(ui, |ui| {
                        for n in names {
                            ui.selectable_value(value, n.clone(), n);
                        }
                    });
            };
            let names = |set: &seized_core::scheme::SchemeSet| {
                set.names().map(str::to_string).collect::<Vec<_>>()
            };
            ui.checkbox(&mut d.settings, i.tr("Compare settings"));
            let settings_names = names(&state.verification_schemes);
            let before = d.settings_scheme.clone();
            combo(
                ui,
                "verify_settings_scheme",
                settings_names,
                &mut d.settings_scheme,
            );
            if d.settings_scheme != before
                && let Some(s) = state.verification_schemes.get(&d.settings_scheme)
            {
                d.compared = vf::compared_paths(&s.values);
            }
            ui.end_row();
            ui.checkbox(&mut d.properties, i.tr("Compare properties"));
            combo(
                ui,
                "verify_properties_scheme",
                names(&state.comparison_schemes),
                &mut d.properties_scheme,
            );
            ui.end_row();
            ui.checkbox(&mut d.checks, i.tr("Perform project checks"));
            combo(
                ui,
                "verify_check_scheme",
                names(&state.check_schemes),
                &mut d.check_scheme,
            );
            ui.end_row();
            ui.checkbox(&mut d.structures, i.tr("Compare project structures"));
            ui.end_row();
            ui.checkbox(&mut d.layers, i.tr("Compare layers"));
            ui.add_enabled(
                d.layers,
                egui::Checkbox::new(&mut d.new_layers, i.tr("Report new layers")),
            );
            ui.end_row();
            ui.checkbox(&mut d.stop_first, i.tr("Stop at the first difference"));
            ui.end_row();
        });
    // PRJ-067, PRJ-068: the settings comparison scheme, its tree of project settings.
    egui::CollapsingHeader::new(i.tr("Settings to be compared"))
        .id_salt("verify_settings_tree")
        .show(ui, |ui| {
            let set = state.verification_schemes.clone();
            if let Some(cmd) =
                crate::widgets::scheme_bar(ui, i, "verification_schemes", &set, &d.settings_scheme)
            {
                let config_root = state.config.root.clone();
                let values = vf::compared_values(&d.compared);
                match crate::widgets::run_scheme_cmd(
                    cmd,
                    crate::widgets::SchemeTarget {
                        set: &mut state.verification_schemes,
                        selected: &d.settings_scheme,
                        origin: SchemeOrigin::User,
                        config_root: &config_root,
                    },
                    &mut d.name,
                    || values,
                    i,
                ) {
                    Ok(out) => {
                        if out.changed {
                            let set = state.verification_schemes.clone();
                            if let Err(e) = state.save_scheme_set(&set) {
                                d.error = Some(e);
                            }
                        }
                        if let Some(n) = out.selected
                            && let Some(s) = state.verification_schemes.get(&n)
                        {
                            d.compared = vf::compared_paths(&s.values);
                            d.settings_scheme = n;
                        }
                    }
                    Err(e) => d.error = Some(e),
                }
            }
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
            });
            let groups = setting_groups(state);
            let all: Vec<&str> = groups.iter().flat_map(|(_, v)| v.iter().copied()).collect();
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    for (group, paths) in &groups {
                        let mut on = vf::is_compared(&d.compared, group);
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut on, "").changed() {
                                d.compared = vf::set_compared(&d.compared, &all, group, on);
                            }
                            egui::CollapsingHeader::new(group.as_str())
                                .id_salt(("verify_group", group.as_str()))
                                .show(ui, |ui| {
                                    for p in paths {
                                        let mut on = vf::is_compared(&d.compared, p);
                                        let label = state
                                            .settings
                                            .registry
                                            .get(p)
                                            .map_or(*p, |def| def.label);
                                        if ui
                                            .checkbox(&mut on, i.tr(label))
                                            .on_hover_text(*p)
                                            .changed()
                                        {
                                            d.compared = vf::set_compared(&d.compared, &all, p, on);
                                        }
                                    }
                                });
                        });
                    }
                });
        });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Verify") {
        Some(true) => match state.verify_project(d) {
            Ok(rows) => {
                state.dialog = Some(Dialog::VerifyResults(ResultsDialog {
                    rows,
                    selected: None,
                }));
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

/// The results dialog; true when it closes.
pub fn results_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ResultsDialog,
) -> bool {
    let overall = vf::overall(&d.rows);
    ui.horizontal(|ui| {
        ui.strong(i.tr("Overall result"));
        ui.label(i.tr(overall.name()));
    });
    egui::Grid::new("verify_results")
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Description"));
            ui.strong(i.tr("Status"));
            ui.end_row();
            for (n, r) in d.rows.iter().enumerate() {
                if ui
                    .selectable_label(d.selected == Some(n), i.tr(r.part.name()))
                    .clicked()
                {
                    d.selected = Some(n);
                }
                ui.label(i.tr(r.status.name()));
                ui.end_row();
            }
        });
    if let Some(r) = d.selected.and_then(|n| d.rows.get(n)) {
        ui.separator();
        ui.label(&r.description);
    }
    ui.separator();
    let mut close = false;
    ui.horizontal(|ui| {
        if ui
            .button(i.tr("Message management"))
            .on_hover_text(i.tr("The details are in message management"))
            .clicked()
        {
            if !crate::dock::contains(&state.dock, crate::dock::Tab::Messages) {
                crate::dock::toggle_panel(
                    &mut state.dock,
                    &mut state.flyouts,
                    crate::dock::Tab::Messages,
                );
            }
            close = true;
        }
        if ui.button(i.tr("Close")).clicked() {
            close = true;
        }
    });
    close
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::value::Value;

    /// A project with a page, and its reference project as the comparison project.
    fn pair(dir: &Path) -> (crate::actions::tests::Checked, std::path::PathBuf) {
        let mut s = test_state(dir);
        s.create_project(dir, "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.ask_generate_reference().unwrap();
        let Some(Dialog::GenerateReference(r)) = s.dialog.take() else {
            panic!("no reference dialog")
        };
        let reference = s.generate_reference(&r).unwrap();
        (s, reference)
    }

    fn row(rows: &[Row], part: Part) -> &Row {
        rows.iter().find(|r| r.part == part).unwrap()
    }

    #[test]
    fn an_unchanged_project_verifies_correct_and_a_changed_setting_warns() {
        // PRJ-068 acceptance: a differing setting makes the settings row and the overall
        // status a warning; the detail is a message in the incoming project.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, reference) = pair(tmp.path());
        let mut d = s.verify_dialog();
        d.comparison = reference.display().to_string();
        d.checks = false;
        let rows = s.verify_project(&d).unwrap();
        for part in [
            Part::Settings,
            Part::Properties,
            Part::Structures,
            Part::Layers,
        ] {
            assert_eq!(
                row(&rows, part).status,
                Status::Correct,
                "{part:?}: {rows:?}"
            );
        }
        assert_eq!(row(&rows, Part::Checks).status, Status::NotCompleted);
        assert_eq!(vf::overall(&rows), Status::NotCompleted);
        s.set_setting(check::LIMIT_SETTING, Value::Int(42)).unwrap();
        let rows = s.verify_project(&d).unwrap();
        assert_eq!(row(&rows, Part::Settings).status, Status::Warning);
        assert_eq!(vf::overall(&rows), Status::Warning);
        let doc = &s.session().unwrap().doc;
        let texts: Vec<String> = doc
            .of_class(check::MESSAGE_CLASS)
            .map(|o| check::text_of(o, |t| t.to_string()))
            .collect();
        assert!(
            texts
                .iter()
                .any(|t| t.starts_with(&format!("Setting {}", check::LIMIT_SETTING))),
            "{texts:?}"
        );
    }

    #[test]
    fn stopping_at_the_first_difference_leaves_the_rest_not_completed() {
        // PRJ-067 acceptance: with a differing setting the later parts are listed as not
        // run.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, reference) = pair(tmp.path());
        s.set_setting(check::LIMIT_SETTING, Value::Int(42)).unwrap();
        let mut d = s.verify_dialog();
        d.comparison = reference.display().to_string();
        d.stop_first = true;
        let rows = s.verify_project(&d).unwrap();
        assert_eq!(row(&rows, Part::Settings).status, Status::Warning);
        for part in [
            Part::Properties,
            Part::Structures,
            Part::Layers,
            Part::Checks,
        ] {
            let r = row(&rows, part);
            assert_eq!(r.status, Status::NotCompleted);
            assert!(
                r.description.contains("first difference"),
                "{}",
                r.description
            );
        }
        // A setting outside the compared ones is no difference.
        let mut d2 = d.clone();
        d2.compared = vec!["project.comparison".into()];
        let rows = s.verify_project(&d2).unwrap();
        assert_eq!(row(&rows, Part::Settings).status, Status::Correct);
    }

    #[test]
    fn a_new_page_is_a_property_difference() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, reference) = pair(tmp.path());
        s.create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let mut d = s.verify_dialog();
        d.comparison = reference.display().to_string();
        d.checks = false;
        let rows = s.verify_project(&d).unwrap();
        assert_eq!(
            row(&rows, Part::Properties).status,
            Status::Warning,
            "{rows:?}"
        );
    }
}
