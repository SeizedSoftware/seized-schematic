//! Work instructions in the 3D document panel (T10.82; spec HPRJ-068): scenarios with their
//! progress, each opened to its steps; a step is added from the view as it is, applied,
//! marked done, given the view again, moved or deleted; a scenario is reset or exported to
//! a PDF with a page and a picture per step.

use eframe::egui;
use seized_core::harness_instructions as hi;
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// The picture of a step in the PDF, in pixels.
const PICTURE: (u32, u32) = (1200, 900);

/// What is typed in the section, and the scenario that is open.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InstructionsDraft {
    pub scenario_name: String,
    pub step: String,
    pub open: Option<ObjectId>,
    pub pdf: String,
}

impl AppState {
    /// Add scenario (HPRJ-068) to document `document`.
    pub fn add_instruction_scenario(
        &mut self,
        document: ObjectId,
        name: &str,
    ) -> Result<ObjectId, String> {
        let (id, c) = hi::add_scenario(self.project_doc()?, document, name);
        self.harness_project_commit("Add scenario", vec![c])?;
        Ok(id)
    }

    /// Add step (HPRJ-068): `short` at the end of `scenario`, with the view as it is now.
    pub fn add_instruction_step(
        &mut self,
        scenario: ObjectId,
        short: &str,
    ) -> Result<ObjectId, String> {
        let (id, c) = hi::add_step(self.project_doc()?, scenario, short, &self.view3d.camera)?;
        self.harness_project_commit("Add step", vec![c])?;
        Ok(id)
    }

    /// Replace view (HPRJ-068): step `step` keeps the view as it is now.
    pub fn replace_instruction_view(&mut self, step: ObjectId) -> Result<(), String> {
        let doc = self.project_doc()?;
        let o = doc.get(step).ok_or("No such step")?;
        let cs = hi::replace_view(doc, o, &self.view3d.camera);
        self.harness_project_commit("Replace view", cs)
    }

    /// Applies step `step` (HPRJ-068): its camera, visibility, cutting planes and
    /// highlights, each when its toggle is on.
    pub fn apply_instruction_step(&mut self, step: ObjectId) -> Result<(), String> {
        let doc = self.project_doc()?;
        let o = doc.get(step).ok_or("No such step")?;
        let (camera, cs) = (hi::camera(o), hi::apply(doc, o));
        if let Some(c) = camera {
            self.view3d.animation = None;
            self.view3d.camera = c;
        }
        if cs.is_empty() {
            return Ok(());
        }
        self.harness_project_commit("Apply step", cs)
    }

    /// Sets a scenario's or step's property `key` (name, details, done or a toggle).
    pub fn set_instruction_value(
        &mut self,
        id: ObjectId,
        key: &str,
        v: Value,
    ) -> Result<(), String> {
        self.harness_project_commit(
            "Work instructions",
            vec![seized_core::command::Change::set(id, key, v)],
        )
    }

    /// Reset (HPRJ-068): scenario `scenario` and its steps unmarked.
    pub fn reset_instruction_scenario(&mut self, scenario: ObjectId) -> Result<(), String> {
        let cs = hi::reset(self.project_doc()?, scenario);
        self.harness_project_commit("Reset", cs)
    }

    /// Moves a scenario or a step one place up or down.
    pub fn shift_instruction(&mut self, id: ObjectId, up: bool) -> Result<(), String> {
        let cs = hi::shift(self.project_doc()?, id, up);
        if cs.is_empty() {
            return Ok(());
        }
        self.harness_project_commit("Move", cs)
    }

    /// Deletes a scenario with its steps, or a step.
    pub fn delete_instruction(&mut self, id: ObjectId) -> Result<(), String> {
        let cs = seized_core::command::remove_subtree(self.project_doc()?, id);
        self.harness_project_commit("Delete", cs)
    }

    /// Exports scenario `scenario` to the PDF `path` (HPRJ-068): a page per step with its
    /// number, description and details over the picture of its scene.
    ///
    /// Each picture is drawn from the document as applying the steps in order leaves it, so
    /// the steps are applied to a copy of the document that replaces the project's only
    /// while the pictures are drawn: the export changes nothing and adds nothing to undo.
    pub fn export_instruction_pdf(
        &mut self,
        scenario: ObjectId,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let sc = doc.get(scenario).ok_or("No such scenario")?;
        let document = sc.parent.ok_or("No such scenario")?;
        let title = sc.text(hi::NAME_KEY).to_string();
        let steps: Vec<seized_core::object::Object> =
            hi::steps(doc, scenario).into_iter().cloned().collect();
        if steps.is_empty() {
            return Err("The scenario has no steps".into());
        }
        let original = doc.clone();
        let camera = self.view3d.camera;
        let background = crate::viewport3d::background(&self.settings);
        let mut pages = Vec::new();
        for (k, step) in steps.iter().enumerate() {
            let p = self.project.as_mut().ok_or("No project is open")?;
            let cs = hi::apply(&p.session.doc, step);
            seized_core::command::apply_raw(&mut p.session.doc, cs);
            self.sync_harness_view(document);
            let img = seized_io::raster3d::render(
                &self.view3d.scene.meshes,
                &self.view3d.scene.models,
                &hi::camera(step).unwrap_or(camera),
                PICTURE,
                background,
            );
            let mut lines = vec![step.text(hi::NAME_KEY).to_string()];
            lines.extend(step.text(hi::DETAILS_KEY).lines().map(str::to_string));
            pages.push(seized_io::pdf::InstructionPage {
                title: format!("{} {} / {}", self.i18n.tr("Step"), k + 1, steps.len()),
                lines,
                image: Some((img.into_raw(), PICTURE.0, PICTURE.1)),
            });
        }
        if let Some(p) = self.project.as_mut() {
            p.session.doc = original;
        }
        self.sync_harness_view(document);
        let project_path = self
            .project
            .as_ref()
            .ok_or("No project is open")?
            .path
            .clone();
        let out_dir = path
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf();
        let vars = self.project_path_vars();
        let mut res = crate::output_ui::OutputResources {
            fonts: &mut self.fonts,
            vars,
            project: &project_path,
            out_dir: &out_dir,
            copy_linked: false,
            copied: Default::default(),
            progress: self.progress.clone(),
        };
        let bytes = seized_io::pdf::instructions(&title, &pages, &mut res)?;
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// The panel section for document `document`.
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    document: ObjectId,
    d: &mut InstructionsDraft,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    egui::CollapsingHeader::new(i.tr("Work instructions"))
        .id_salt(("harness_instructions", document))
        .show(ui, |ui| {
            let scenarios = hi::scenarios(doc, document);
            if d.open.is_some_and(|o| !scenarios.iter().any(|s| s.id == o)) {
                d.open = None;
            }
            for sc in &scenarios {
                let id = sc.id;
                let (done, all) = hi::progress(doc, id);
                ui.horizontal(|ui| {
                    let mut finished = hi::is_done(sc);
                    if ui.checkbox(&mut finished, "").changed() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_instruction_value(id, hi::DONE_KEY, Value::Bool(finished))
                        }));
                    }
                    let label = format!("{} ({done}/{all})", sc.text(hi::NAME_KEY));
                    if ui.selectable_label(d.open == Some(id), label).clicked() {
                        d.open = (d.open != Some(id)).then_some(id);
                    }
                    order_buttons(ui, id, asks);
                    if ui.small_button(i.tr("Delete")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| s.delete_instruction(id)));
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut d.scenario_name).desired_width(140.0));
                if crate::widgets::add_button(ui, i.tr("Add scenario"), true) {
                    let name = std::mem::take(&mut d.scenario_name);
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.add_instruction_scenario(document, &name).map(drop)
                    }));
                }
            });
            let Some(open) = d.open else { return };
            ui.separator();
            for (k, step) in hi::steps(doc, open).iter().enumerate() {
                let id = step.id;
                ui.horizontal_wrapped(|ui| {
                    let mut finished = hi::is_done(step);
                    if ui.checkbox(&mut finished, "").changed() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_instruction_value(id, hi::DONE_KEY, Value::Bool(finished))
                        }));
                    }
                    ui.label(format!("{}. {}", k + 1, step.text(hi::NAME_KEY)));
                    if ui.small_button(i.tr("Apply")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.apply_instruction_step(id)
                        }));
                    }
                    if ui.small_button(i.tr("Replace view")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.replace_instruction_view(id)
                        }));
                    }
                    order_buttons(ui, id, asks);
                    if ui.small_button(i.tr("Delete")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| s.delete_instruction(id)));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for (k, label) in hi::USE_KEYS.iter().zip([
                        "Camera",
                        "Visibility",
                        "Cutting planes",
                        "Highlight",
                    ]) {
                        let mut on = step.get(k).and_then(Value::as_bool) != Some(false);
                        if ui.checkbox(&mut on, i.tr(label)).changed() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.set_instruction_value(id, k, Value::Bool(on))
                            }));
                        }
                    }
                });
                let mut details = step.text(hi::DETAILS_KEY).to_string();
                if crate::widgets::kept(ui, id, &mut details, |ui, t| {
                    ui.add(
                        crate::widgets::multiline(t)
                            .desired_rows(2)
                            .hint_text(i.tr("Details")),
                    )
                }) {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_instruction_value(id, hi::DETAILS_KEY, Value::Text(details))
                    }));
                }
            }
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut d.step).desired_width(140.0));
                if crate::widgets::add_button(ui, i.tr("Add step"), true) {
                    let short = std::mem::take(&mut d.step);
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.add_instruction_step(open, &short).map(drop)
                    }));
                }
                if ui.button(i.tr("Reset")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.reset_instruction_scenario(open)
                    }));
                }
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("PDF file"));
                ui.add(egui::TextEdit::singleline(&mut d.pdf).desired_width(160.0));
                if ui.button(i.tr("Export")).clicked() {
                    let path = std::path::PathBuf::from(d.pdf.trim());
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.export_instruction_pdf(open, &path)
                    }));
                }
            });
        });
}

fn order_buttons(ui: &mut egui::Ui, id: ObjectId, asks: &mut Vec<Ask>) {
    for (t, up) in [("⏶", true), ("⏷", false)] {
        if ui.small_button(t).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.shift_instruction(id, up)
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_project as hpj;

    #[test]
    fn a_two_step_scenario_exports_a_page_per_step_and_changes_nothing() {
        // HPRJ-068 AC: a scenario with two steps exports a PDF of two pages.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            &tmp.path().join("w"),
            "Car",
            &["A".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = s.project_doc().unwrap();
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let sc = s.add_instruction_scenario(ws, "Assembly").unwrap();
        s.add_instruction_step(sc, "Place the housing").unwrap();
        s.set_cutting_on(ws, true).unwrap();
        let second = s.add_instruction_step(sc, "Fit the seal").unwrap();
        s.set_instruction_value(second, hi::DETAILS_KEY, Value::Text("Press in.".into()))
            .unwrap();
        // Applying the first step turns the cutting planes off again.
        let first = hi::steps(s.project_doc().unwrap(), sc)[0].id;
        s.apply_instruction_step(first).unwrap();
        let on = |s: &AppState| {
            seized_core::harness_cutting::is_on(s.project_doc().unwrap().get(ws).unwrap())
        };
        assert!(!on(&s));
        s.set_instruction_value(first, hi::DONE_KEY, Value::Bool(true))
            .unwrap();
        assert_eq!(hi::progress(s.project_doc().unwrap(), sc), (1, 2));
        let before = s.project_doc().unwrap().clone();
        let undo = s.session().unwrap().history.mark();
        let file = tmp.path().join("assembly.pdf");
        s.export_instruction_pdf(sc, &file).unwrap();
        let pdf = lopdf::Document::load(&file).unwrap();
        assert_eq!(pdf.get_pages().len(), 2);
        assert_eq!(*s.project_doc().unwrap(), before);
        assert_eq!(s.session().unwrap().history.mark(), undo);
        s.reset_instruction_scenario(sc).unwrap();
        assert_eq!(hi::progress(s.project_doc().unwrap(), sc), (0, 2));
        s.delete_instruction(sc).unwrap();
        assert!(hi::scenarios(s.project_doc().unwrap(), ws).is_empty());
    }
}
