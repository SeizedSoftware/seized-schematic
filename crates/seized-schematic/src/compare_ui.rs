//! Reference projects and property comparison in the app (T6.14, ADR-0090; spec PDAT-041,
//! PDAT-042, PDAT-046): Generate reference project, Compare projects and the comparison
//! results with Reset to old value and Go to.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::compare::{self as cm, Kind};
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::revision as rv;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// Generate reference project (PDAT-041).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReferenceDialog {
    pub dir: String,
    pub name: String,
    pub temporary: bool,
    pub error: Option<String>,
}

/// The scheme group of property comparison (PDAT-043).
pub const COMPARISON_SCHEMES: &str = "comparison";

/// The shipped comparison scheme: every property of every object (PDAT-043).
pub fn default_schemes() -> seized_core::scheme::SchemeSet {
    seized_core::scheme::SchemeSet::new(COMPARISON_SCHEMES, cm::Scheme::default().to_values())
}

/// Compare projects (PDAT-042).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CompareDialog {
    /// The comparison scheme (PDAT-043) by name, its rules as edited and a new scheme's name.
    pub scheme: String,
    pub rules: Vec<RuleRow>,
    pub scheme_name: String,
    /// Alternative identification (PDAT-044).
    pub alternative: bool,
    /// The structure identifier replacement scheme (PDAT-045) as edited.
    pub replacements: Vec<(seized_core::identifier::Block, String, String)>,
    /// Only the project's own reference projects are offered (else any project file).
    pub associated_only: bool,
    /// The reference project's file.
    pub reference: String,
    /// The results are added to the stored ones instead of replacing them.
    pub collect: bool,
    /// The differences are marked in the project, with this text (PDAT-042).
    pub set_markers: bool,
    pub marker_text: String,
    pub error: Option<String>,
}

/// One class of a comparison scheme as edited (PDAT-043).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RuleRow {
    pub class: String,
    /// The compared properties, comma-separated; empty: all.
    pub keys: String,
    pub new_deleted: bool,
}

fn rows_of(s: &cm::Scheme) -> Vec<RuleRow> {
    s.rules
        .iter()
        .map(|(class, r)| RuleRow {
            class: class.clone(),
            keys: r.keys.join(", "),
            new_deleted: r.new_deleted,
        })
        .collect()
}

fn scheme_of(rows: &[RuleRow]) -> cm::Scheme {
    cm::Scheme {
        rules: rows
            .iter()
            .filter(|r| !r.class.trim().is_empty())
            .map(|r| {
                (
                    r.class.trim().to_string(),
                    cm::Rule {
                        keys: r
                            .keys
                            .split(',')
                            .map(str::trim)
                            .filter(|k| !k.is_empty())
                            .map(str::to_string)
                            .collect(),
                        new_deleted: r.new_deleted,
                    },
                )
            })
            .collect(),
    }
}

impl AppState {
    /// Opens Generate reference project with a suggested name (PDAT-041).
    pub fn ask_generate_reference(&mut self) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        if p.is_read_only() {
            return Err("the project is open read-only".into());
        }
        let n = rv::references(&p.session.doc).len() + 1;
        let dir = p
            .path
            .parent()
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        self.dialog = Some(Dialog::GenerateReference(ReferenceDialog {
            dir,
            name: format!("Reference_{}_{n}", p.name()),
            temporary: false,
            error: None,
        }));
        Ok(())
    }

    /// Generates reference project `d` (PDAT-041): a copy with the project's object ids,
    /// its creator and date, temporary or kept, and the original's name, its file completed
    /// so it opens only read-only; the original lists it. Returns its file.
    pub fn generate_reference(&mut self, d: &ReferenceDialog) -> Result<PathBuf, String> {
        use seized_core::command::Change;
        use seized_core::value::Value;
        let (source, original, identity) = {
            let p = self.project.as_ref().ok_or("no project is open")?;
            if p.is_read_only() {
                return Err("the project is open read-only".into());
            }
            // The copy keeps the original's identity, so comparing reports no change of it.
            let root = p.session.doc.get(p.root).ok_or("no project object")?;
            let identity: Vec<(String, Option<Value>)> =
                ["project_name", "creator", "creation_date"]
                    .iter()
                    .map(|k| (k.to_string(), root.get(k).cloned()))
                    .collect();
            (p.path.clone(), p.name(), identity)
        };
        let name = d.name.trim();
        if name.is_empty() {
            return Err("Enter the reference project's name".into());
        }
        let options = seized_store::basic_project::CreateOptions::default();
        let (user, now) = (self.editor(), self.env.now());
        let mut copy = seized_store::basic_project::copy_reference(
            &source,
            Path::new(d.dir.trim()),
            name,
            &options,
            self.env.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        let path = copy.path.clone();
        let root = copy.root;
        let mut changes = vec![
            Change::set(root, rv::TEMPORARY_REFERENCE_KEY, Value::Bool(d.temporary)),
            Change::set(root, rv::ORIGINAL_KEY, Value::Text(original)),
            Change::set(root, rv::REFERENCE_CREATOR_KEY, Value::Text(user)),
            Change::set(root, rv::REFERENCE_DATE_KEY, Value::DateTime(now)),
            // The copy lists no references of its own.
            Change::SetProp {
                id: root,
                key: rv::REFERENCES_KEY.into(),
                slot: 0,
                value: None,
            },
        ];
        changes.extend(identity.into_iter().map(|(key, value)| Change::SetProp {
            id: root,
            key,
            slot: 0,
            value,
        }));
        copy.session
            .commit_system("reference", changes)
            .map_err(|e| e.to_string())?;
        drop(copy);
        seized_store::project_file::set_state(
            &path,
            seized_store::project_file::ProjectState::Completed,
        )
        .map_err(|e| e.to_string())?;
        let reference = rv::Reference {
            path: path.display().to_string(),
            temporary: d.temporary,
        };
        let label = self.i18n.tr("Generate reference project").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        if let Some(c) = rv::add_reference(&p.session.doc, &reference) {
            p.session
                .commit_system(&label, vec![c])
                .map_err(|e| e.to_string())?;
        }
        Ok(path)
    }

    /// The project's reference projects still at their place (PDAT-041: associated).
    pub fn associated_references(&self) -> Vec<rv::Reference> {
        self.session()
            .map(|s| {
                rv::references(&s.doc)
                    .into_iter()
                    .filter(|r| Path::new(&r.path).is_file())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Opens Compare projects (PDAT-042), the newest associated reference preselected.
    pub fn ask_compare(&mut self) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let reference = self
            .associated_references()
            .last()
            .map(|r| r.path.clone())
            .unwrap_or_default();
        let scheme = seized_core::scheme::DEFAULT_SCHEME.to_string();
        let rules = self
            .comparison_schemes
            .get(&scheme)
            .map(|s| rows_of(&cm::Scheme::from_values(&s.values)))
            .unwrap_or_default();
        let replacements =
            cm::Replacements::from_text(&self.settings.text(cm::REPLACEMENTS_SETTING)).rows;
        self.dialog = Some(Dialog::CompareProjects(CompareDialog {
            scheme,
            rules,
            scheme_name: String::new(),
            alternative: false,
            replacements,
            associated_only: true,
            reference,
            collect: false,
            set_markers: true,
            marker_text: String::new(),
            error: None,
        }));
        Ok(())
    }

    /// Compares the project with `d`'s reference (PDAT-042), storing the differences as
    /// its comparison results; returns how many.
    pub fn compare_projects(&mut self, d: &CompareDialog) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let path = Path::new(d.reference.trim());
        if d.reference.trim().is_empty() {
            return Err("Choose the reference project".into());
        }
        let reference = seized_store::project_file::open(
            path,
            seized_store::project_file::OpenMode::ReadOnly,
            self.env.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        // PDAT-045: the replacement scheme is the project's.
        let replacements = cm::Replacements {
            rows: d
                .replacements
                .iter()
                .filter(|(_, a, b)| !a.trim().is_empty() && !b.trim().is_empty())
                .cloned()
                .collect(),
        };
        self.set_setting(
            cm::REPLACEMENTS_SETTING,
            seized_core::value::Value::Text(replacements.to_text()),
        )?;
        let matching = if d.alternative {
            cm::Matching::Alternative
        } else {
            cm::Matching::Id
        };
        let p = self.project.as_ref().ok_or("no project is open")?;
        let diffs = cm::compare(
            &p.session.doc,
            &reference.session.doc,
            &scheme_of(&d.rules),
            &replacements,
            matching,
        );
        drop(reference);
        let mut changes = cm::store(&p.session.doc, p.root, &diffs, d.collect);
        if d.set_markers {
            changes.extend(cm::markers(&p.session.doc, &diffs, &d.marker_text));
        }
        let label = self.i18n.tr("Compare projects").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(diffs.len())
    }

    /// Add revision markers (PDAT-050): the stored comparison results marked again.
    pub fn add_comparison_markers(&mut self) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let label = self.i18n.tr("Add revision markers").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let diffs: Vec<cm::Diff> = cm::results(&p.session.doc)
            .into_iter()
            .map(|(_, d)| d)
            .collect();
        let changes = cm::markers(&p.session.doc, &diffs, "");
        let n = changes
            .iter()
            .filter(|c| matches!(c, seized_core::command::Change::SetProp { key, .. } if key == rv::MARKER_KEY))
            .count();
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(n)
    }

    /// Reset to old value (PDAT-046) of stored result `result`.
    pub fn reset_comparison_result(&mut self, result: ObjectId) -> Result<(), String> {
        let label = self.i18n.tr("Reset to old value").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let (_, d) = cm::results(&p.session.doc)
            .into_iter()
            .find(|(id, _)| *id == result)
            .ok_or("The result is gone")?;
        let change = cm::reset(
            &p.session.doc,
            &d,
            seized_core::props::PropertyRegistry::shared(),
        )?;
        p.session
            .commit(&label, vec![change])
            .map_err(|e| e.to_string())
    }

    /// Synchronise selection (PDAT-046), from the editor: the first result whose object is
    /// selected in the editor.
    pub fn comparison_result_of_editor(&self, rows: &[(ObjectId, cm::Diff)]) -> Option<ObjectId> {
        rows.iter()
            .find(|(_, r)| self.element_selection.ids.contains(&r.object))
            .map(|(id, _)| *id)
    }

    /// Synchronise selection (PDAT-046), to the navigators: a page is selected in the page
    /// navigator, a function in the device navigator, anything else by its page.
    pub fn mark_comparison_result(&mut self, d: &cm::Diff) {
        if d.class == seized_core::props::class::PAGE {
            crate::navigator::select_pages(self, &[d.object]);
        } else if d.class == seized_core::function::CLASS {
            self.device_nav.selected = vec![d.object];
        } else if let Some(page) = d.page {
            crate::navigator::select_pages(self, &[page]);
        }
    }

    /// Go to the result's object on its page (PDAT-046).
    pub fn go_to_comparison_result(&mut self, d: &cm::Diff) -> Result<(), String> {
        let page = d.page.ok_or("The object lies on no page")?;
        if self.session().and_then(|s| s.doc.get(page)).is_none() {
            return Err("The page is not in the project".into());
        }
        self.open_page(page);
        self.element_selection.page = Some(page);
        self.element_selection.ids = [d.object].into_iter().collect();
        Ok(())
    }
}

/// Generate reference project; returns true when it closes.
pub fn reference_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ReferenceDialog,
) -> bool {
    egui::Grid::new("reference_project")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Folder"));
            ui.text_edit_singleline(&mut d.dir).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Project name"));
            ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("User"));
            ui.label(state.editor());
            ui.end_row();
        });
    ui.checkbox(&mut d.temporary, i.tr("Temporary reference project"));
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.generate_reference(d) {
            Ok(path) => {
                state.status = format!("{} {}", i.tr("Reference project:"), path.display());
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

/// Compare projects; returns true when it closes (and shows the results).
pub fn compare_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut CompareDialog,
) -> bool {
    ui.checkbox(
        &mut d.associated_only,
        i.tr("Show only associated reference projects"),
    );
    if d.associated_only {
        let refs = state.associated_references();
        egui::ComboBox::from_label(i.tr("Compare with"))
            .selected_text(d.reference.clone())
            .show_ui(ui, |ui| {
                for r in refs {
                    ui.selectable_value(&mut d.reference, r.path.clone(), &r.path);
                }
            });
    } else {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Compare with"));
            ui.text_edit_singleline(&mut d.reference).labelled_by(l.id);
            if ui.button("…").clicked()
                && let Some(p) = state.picker.pick_project(&state.projects_dir)
            {
                d.reference = p.display().to_string();
            }
        });
    }
    ui.checkbox(&mut d.collect, i.tr("Collect results"));
    ui.horizontal(|ui| {
        ui.checkbox(&mut d.set_markers, i.tr("Set revision markers"));
        let l = ui.label(i.tr("Revision marker text"));
        ui.add_enabled(
            d.set_markers,
            egui::TextEdit::singleline(&mut d.marker_text),
        )
        .labelled_by(l.id);
    });
    ui.checkbox(&mut d.alternative, i.tr("Alternative identification"));
    ui.separator();
    // PDAT-043: the comparison scheme, chosen and edited.
    {
        use crate::widgets::{SchemeTarget, run_scheme_cmd, scheme_bar};
        use seized_core::scheme::SchemeOrigin;
        if let Some(cmd) = scheme_bar(
            ui,
            i,
            "comparison_scheme",
            &state.comparison_schemes,
            &d.scheme,
        ) {
            let current = scheme_of(&d.rules).to_values();
            let config_root = state.config.root.clone();
            let result = run_scheme_cmd(
                cmd,
                SchemeTarget {
                    set: &mut state.comparison_schemes,
                    selected: &d.scheme,
                    origin: SchemeOrigin::User,
                    config_root: &config_root,
                },
                &mut d.scheme_name,
                || current,
                i,
            )
            .and_then(|out| {
                if let Some(n) = out.selected {
                    d.rules = state
                        .comparison_schemes
                        .get(&n)
                        .map(|s| rows_of(&cm::Scheme::from_values(&s.values)))
                        .unwrap_or_default();
                    d.scheme = n;
                }
                if let Some(m) = out.status {
                    state.status = m;
                }
                if out.changed {
                    state.save_user_schemes(&state.comparison_schemes)?;
                }
                Ok(())
            });
            d.error = result.err();
        }
        ui.weak(i.tr("No rows: every property of every object is compared."));
        egui::Grid::new("comparison_rules")
            .striped(true)
            .show(ui, |ui| {
                for h in [
                    "Object type",
                    "Compared properties",
                    "Include deleted and new objects",
                    "",
                ] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                let mut gone = None;
                for (k, r) in d.rules.iter_mut().enumerate() {
                    ui.text_edit_singleline(&mut r.class);
                    ui.text_edit_singleline(&mut r.keys);
                    ui.checkbox(&mut r.new_deleted, "");
                    if ui.button(i.tr("Delete")).clicked() {
                        gone = Some(k);
                    }
                    ui.end_row();
                }
                if let Some(k) = gone {
                    d.rules.remove(k);
                }
            });
        if ui.button(i.tr("New")).clicked() {
            d.rules.push(RuleRow {
                new_deleted: true,
                ..Default::default()
            });
        }
    }
    ui.separator();
    // PDAT-045: identifiers renamed since the reference.
    ui.strong(i.tr("Structure identifier replacement scheme"));
    egui::Grid::new("comparison_replacements")
        .striped(true)
        .show(ui, |ui| {
            for h in [
                "Identifier",
                "Designation (reference project)",
                "Designation (project)",
                "",
            ] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            let mut gone = None;
            for (k, (block, old, new)) in d.replacements.iter_mut().enumerate() {
                egui::ComboBox::from_id_salt(("replacement_block", k))
                    .selected_text(i.tr(block.label()))
                    .show_ui(ui, |ui| {
                        for b in seized_core::identifier::Block::ALL {
                            ui.selectable_value(block, b, i.tr(b.label()));
                        }
                    });
                ui.text_edit_singleline(old);
                ui.text_edit_singleline(new);
                if ui.button(i.tr("Delete")).clicked() {
                    gone = Some(k);
                }
                ui.end_row();
            }
            if let Some(k) = gone {
                d.replacements.remove(k);
            }
        });
    if ui.button(i.tr("New")).clicked() {
        d.replacements.push((
            seized_core::identifier::Block::Device,
            String::new(),
            String::new(),
        ));
    }
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Compare") {
        Some(true) => match state.compare_projects(d) {
            Ok(n) => {
                state.status = format!("{} {n}", i.tr("Differences found:"));
                state.dialog = Some(Dialog::ComparisonResults(ResultsDialog::default()));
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

/// The comparison results (PDAT-046).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResultsDialog {
    pub selected: Option<ObjectId>,
    pub error: Option<String>,
}

/// The comparison results; returns true when it closes.
pub fn results_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ResultsDialog,
) -> bool {
    let Some(doc) = state.session().map(|s| s.doc.clone()) else {
        return true;
    };
    let fmt = state.display_format();
    let rows = cm::results(&doc);
    let limit = usize::try_from(state.settings.int(cm::MAX_SHOWN_SETTING)).unwrap_or(1000);
    let c = state.completion();
    ui.label(format!("{} {}", rows.len(), i.tr("differences")));
    let mut act: Option<(ObjectId, bool)> = None;
    egui::ScrollArea::both().max_height(360.0).show(ui, |ui| {
        egui::Grid::new("comparison_results")
            .striped(true)
            .show(ui, |ui| {
                for h in [
                    "Object type",
                    "Name",
                    "Page",
                    "Kind of change",
                    "Property",
                    "Previous value",
                    "New value",
                ] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for (id, r) in rows.iter().take(limit) {
                    let sel = d.selected == Some(*id);
                    let name = doc
                        .get(r.object)
                        .map(|o| seized_core::device_tag::shown(&doc, o, &c))
                        .unwrap_or_default();
                    let resp = ui
                        .selectable_label(sel, i.tr(&crate::property_panel::class_label(&r.class)));
                    if resp.clicked() {
                        d.selected = Some(*id);
                    }
                    if resp.double_clicked() {
                        act = Some((*id, false));
                    }
                    ui.label(name);
                    ui.label(
                        r.page
                            .and_then(|p| doc.get(p))
                            .map(|p| seized_core::page::PageRef(p).full_name(&state.page_structure))
                            .unwrap_or_default(),
                    );
                    ui.label(i.tr(r.kind.name()));
                    ui.label(if r.key.is_empty() {
                        String::new()
                    } else {
                        crate::property_panel::class_label(&r.key)
                    });
                    ui.label(r.old.as_ref().map(|v| v.display(&fmt)).unwrap_or_default());
                    ui.label(r.new.as_ref().map(|v| v.display(&fmt)).unwrap_or_default());
                    ui.end_row();
                }
            });
    });
    let selected = d
        .selected
        .and_then(|s| rows.iter().find(|(id, _)| *id == s).map(|(_, r)| r.clone()));
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                selected.as_ref().is_some_and(|r| r.kind == Kind::Changed),
                egui::Button::new(i.tr("Reset to old value")),
            )
            .clicked()
            && let Some(s) = d.selected
        {
            act = Some((s, true));
        }
        if ui
            .add_enabled(
                selected.is_some(),
                egui::Button::new(i.tr("Go to (graphic)")),
            )
            .clicked()
            && let Some(s) = d.selected
        {
            act = Some((s, false));
        }
        // PDAT-046: the row of what the editor has selected, and its object in the
        // navigators.
        if ui
            .button(i.tr("Synchronise selection"))
            .on_hover_text(
                i.tr("Mark the row of the editor's selection and its object in the navigators"),
            )
            .clicked()
        {
            if let Some(id) = state.comparison_result_of_editor(&rows) {
                d.selected = Some(id);
            }
            if let Some(r) = d
                .selected
                .and_then(|s| rows.iter().find(|(id, _)| *id == s))
                .map(|(_, r)| r.clone())
            {
                state.mark_comparison_result(&r);
            }
        }
    });
    if let Some((id, reset)) = act {
        let row = rows.iter().find(|(x, _)| *x == id).map(|(_, r)| r.clone());
        d.error = match (reset, row) {
            (true, _) => state.reset_comparison_result(id).err(),
            (false, Some(r)) => state.go_to_comparison_result(&r).err(),
            (false, None) => None,
        };
    }
    crate::backstage::show_error(ui, &d.error);
    ui.button(i.tr("Close")).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;
    use seized_core::value::{MlText, Value};
    use seized_geom::Point;

    #[test]
    fn a_temporary_reference_is_deleted_without_the_right_a_kept_one_is_not() {
        // PDAT-041 AC, from project management and from the File menu.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_management_db(&tmp.path().join("management.db"))
            .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        let mut made = Vec::new();
        for (name, temporary) in [("Kept", false), ("Temporary", true), ("Opened", true)] {
            let d = ReferenceDialog {
                dir: tmp.path().display().to_string(),
                name: name.into(),
                temporary,
                error: None,
            };
            made.push(s.generate_reference(&d).unwrap());
        }
        s.rights = seized_core::rights::Effective::Some(Default::default());
        let e = s
            .management_delete(std::slice::from_ref(&made[0]))
            .unwrap_err();
        assert!(e.contains("no right to delete reference projects"), "{e}");
        s.management_delete(std::slice::from_ref(&made[1])).unwrap();
        assert!(made[0].exists() && !made[1].exists());
        s.close_project();
        s.open_project(&made[2], seized_store::project_file::OpenMode::ReadOnly)
            .unwrap();
        s.delete_active_project().unwrap();
        assert!(!made[2].exists());

        s.rights = seized_core::rights::Effective::All;
        s.management_delete(std::slice::from_ref(&made[0])).unwrap();
        assert!(!made[0].exists());
    }

    #[test]
    fn a_reference_compares_to_one_row_for_one_changed_function_text() {
        // T6.14 AC (PDAT-042): two projects differing by one function text give exactly one
        // change row; PDAT-041: the reference is a write-protected copy the original lists;
        // PDAT-046: resetting the row writes the old text back.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        let k = s
            .place_symbol(
                page,
                Point::new(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let lang = s.source_lang();
        let set_text = |s: &mut AppState, t: &str| {
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit(
                    "text",
                    vec![seized_core::command::Change::set(
                        k,
                        seized_core::function::FUNCTION_TEXT_KEY,
                        Value::MlText(MlText::single(lang.clone(), t)),
                    )],
                )
                .unwrap();
        };
        set_text(&mut s, "Pump");
        reg.execute(&mut s, "data.reference_generate", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::GenerateReference(mut d)) = s.dialog.take() else {
            panic!("the dialog opens")
        };
        d.temporary = true;
        let path = s.generate_reference(&d).unwrap();
        assert!(path.is_file());
        assert_eq!(
            seized_store::project_file::read_project_file(&path)
                .unwrap()
                .state,
            seized_store::project_file::ProjectState::Completed,
            "the reference opens only read-only"
        );
        let refs = s.associated_references();
        assert_eq!(refs.len(), 1);
        assert!(refs[0].temporary);
        set_text(&mut s, "Fan");
        reg.execute(&mut s, "data.compare_projects", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::CompareProjects(c)) = s.dialog.take() else {
            panic!()
        };
        assert_eq!(c.reference, path.display().to_string(), "preselected");
        let n = s.compare_projects(&c).unwrap();
        assert_eq!(n, 1);
        let results = cm::results(&s.session().unwrap().doc);
        assert_eq!(results.len(), 1);
        let (id, row) = &results[0];
        assert_eq!(row.object, k);
        assert_eq!(row.key, seized_core::function::FUNCTION_TEXT_KEY);
        // PDAT-046: Synchronise selection: the editor's selected function marks its row,
        // and the row marks the function in the device navigator.
        s.element_selection.page = Some(page);
        s.element_selection.ids = [k].into_iter().collect();
        assert_eq!(s.comparison_result_of_editor(&results), Some(*id));
        s.mark_comparison_result(row);
        assert_eq!(s.device_nav.selected, [k]);
        s.reset_comparison_result(*id).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.get(k)
                .unwrap()
                .get(seized_core::function::FUNCTION_TEXT_KEY)
                .and_then(Value::as_ml)
                .and_then(|m| m.get_exact(&lang)),
            Some("Pump")
        );
        // Comparing again: no difference left but the results themselves are no difference.
        assert_eq!(s.compare_projects(&c).unwrap(), 0);
        // PDAT-043: a scheme comparing only function texts ignores a DT change; PDAT-045:
        // the replacement rows are the project's setting.
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "dt",
                vec![seized_core::command::Change::set(
                    k,
                    seized_core::identifier::Block::Device.key(),
                    Value::Text("K9".into()),
                )],
            )
            .unwrap();
        let mut c = c;
        assert_eq!(
            s.compare_projects(&c).unwrap(),
            1,
            "only the DT, no derived data"
        );
        let rows = cm::results(&s.session().unwrap().doc);
        assert!(
            rows.iter().any(
                |(_, r)| r.object == k && r.key == seized_core::identifier::Block::Device.key()
            ),
            "the DT change"
        );
        c.rules = vec![RuleRow {
            class: seized_core::function::CLASS.into(),
            keys: seized_core::function::FUNCTION_TEXT_KEY.into(),
            new_deleted: false,
        }];
        c.replacements = vec![(
            seized_core::identifier::Block::Device,
            "K1".into(),
            "K9".into(),
        )];
        assert_eq!(s.compare_projects(&c).unwrap(), 0);
        assert_eq!(
            cm::Replacements::from_text(&s.settings.text(cm::REPLACEMENTS_SETTING)).rows,
            c.replacements
        );
    }
}
