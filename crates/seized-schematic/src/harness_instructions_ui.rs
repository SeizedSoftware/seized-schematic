//! Work instructions (T14.23; spec HPRJ-068): a window with the scenarios of the open 3D
//! document, the steps of a scenario with a picture of each, and a step with its text; copy
//! and paste, ordering by dragging, and the export of scenarios to a PDF.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use eframe::egui;
use seized_core::harness_exchange_prefs as xp;
use seized_core::harness_instructions as hi;
use seized_core::harness_rich as rich;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::value::Value;
use seized_geom::view3d::Camera;
use seized_io::pdf::instructions as pdf;

use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::picker::FileKind;
use crate::render3d::{Frame3d, Scene};
use crate::state::AppState;
use crate::widgets::{name_control, text_field};

/// The picture of a step in the PDF, in pixels.
const PICTURE: (u32, u32) = (1200, 900);

/// What the toggles of a step are called, as in [`hi::USE_KEYS`].
const TOGGLES: [&str; 4] = [
    "Restores camera state",
    "Restores visibility state",
    "Restores cutting planes state",
    "Restores permanent highlight state",
];

/// The window: the list of scenarios, else the scenario or the step that is open.
#[derive(Debug, Clone, PartialEq)]
pub struct InstructionsWindow {
    pub scenario: Option<ObjectId>,
    pub step: Option<ObjectId>,
    /// Of the list shown, in the order they were chosen.
    pub selected: Vec<ObjectId>,
    /// Apply view when changing steps.
    pub apply: bool,
    /// The dialog of the PDF, with its file.
    pub pdf: Option<String>,
    pub message: Option<String>,
}

impl Default for InstructionsWindow {
    fn default() -> Self {
        InstructionsWindow {
            scenario: None,
            step: None,
            selected: Vec::new(),
            apply: true,
            pdf: None,
            message: None,
        }
    }
}

/// The scenes in the pictures of the steps, each for the project's state it shows.
#[derive(Debug, Default)]
pub struct StepPictures {
    made: HashMap<ObjectId, (u64, Arc<Scene>)>,
    /// Counts the scenes made, so the renderer never takes a new one for an old one.
    scenes: u64,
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

    /// Sets a scenario's or step's property `key` (name, details or a toggle).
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

    /// Done (HPRJ-068): `ids` marked as finished, or not.
    pub fn finish_instructions(&mut self, ids: &[ObjectId], done: bool) -> Result<(), String> {
        let cs = ids.iter().map(|id| hi::set_done(*id, done)).collect();
        self.harness_project_commit("Mark as finished", cs)
    }

    /// Reset (HPRJ-068): the marks of `ids` taken off, those of a scenario's steps too.
    pub fn reset_instructions(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = self.project_doc()?;
        let cs = ids.iter().flat_map(|id| hi::reset(doc, *id)).collect();
        self.harness_project_commit("Reset", cs)
    }

    /// Puts scenarios or steps `ids` before the `place`th of their list.
    pub fn arrange_instructions(&mut self, ids: &[ObjectId], place: usize) -> Result<(), String> {
        let cs = hi::arrange(self.project_doc()?, ids, place);
        if cs.is_empty() {
            return Ok(());
        }
        self.harness_project_commit("Move", cs)
    }

    /// Deletes scenarios with their steps, or steps.
    pub fn delete_instructions(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = self.project_doc()?;
        let cs = ids
            .iter()
            .flat_map(|id| seized_core::command::remove_subtree(doc, *id))
            .collect();
        self.harness_project_commit("Delete", cs)
    }

    /// Copies scenarios or steps `ids` of `document`; they can be pasted into any document,
    /// of another project too.
    pub fn copy_instructions(
        &mut self,
        document: ObjectId,
        ids: &[ObjectId],
    ) -> Result<(), String> {
        let clip = hi::copy(self.project_doc()?, document, ids);
        self.harness_instructions_clip = Some(clip.ok_or("Select what to copy")?);
        Ok(())
    }

    /// Pastes what was copied: scenarios into `document`, steps into `scenario`.
    pub fn paste_instructions(
        &mut self,
        document: ObjectId,
        scenario: Option<ObjectId>,
    ) -> Result<Vec<ObjectId>, String> {
        let clip = self
            .harness_instructions_clip
            .as_ref()
            .ok_or("Nothing was copied")?;
        let (ids, cs) = hi::paste(self.project_doc()?, document, scenario, clip)?;
        self.harness_project_commit("Paste", cs)?;
        Ok(ids)
    }

    /// Exports `scenarios` of `document` to the PDF `path` (HPRJ-068), laid out as the
    /// settings say. The project stays as it is.
    pub fn export_instruction_pdf(
        &mut self,
        document: ObjectId,
        scenarios: &[ObjectId],
        path: &Path,
    ) -> Result<(), String> {
        let doc = self.project_doc()?.clone();
        let background = crate::viewport3d::background(&self.settings);
        let mut out = Vec::new();
        for sc in hi::scenarios(&doc, document) {
            let steps = hi::steps(&doc, sc.id);
            if !scenarios.contains(&sc.id) || steps.is_empty() {
                continue;
            }
            let mut pages = Vec::new();
            for (k, step) in steps.iter().enumerate() {
                let meshes = self.harness_meshes_in(hi::seen_in(&doc, step.id), document);
                let camera = self.step_camera(step, (f64::from(PICTURE.0), f64::from(PICTURE.1)));
                let img = seized_io::raster3d::render(&meshes, &[], &camera, PICTURE, background);
                pages.push(pdf::Step {
                    title: format!("{}. {}", k + 1, step.text(hi::NAME_KEY)),
                    text: rich::lines(step.text(hi::DETAILS_KEY)),
                    picture: Some((img.into_raw(), PICTURE.0, PICTURE.1)),
                });
            }
            out.push(pdf::Scenario {
                name: sc.text(hi::NAME_KEY).to_string(),
                text: rich::lines(sc.text(hi::DETAILS_KEY)),
                steps: pages,
            });
        }
        let title = match &out[..] {
            [] => return Err("The scenario has no steps".into()),
            [one] => one.name.clone(),
            _ => doc
                .get(document)
                .map(|d| d.text(seized_core::harness_project::NAME_KEY).to_string())
                .unwrap_or_default(),
        };
        let s = &self.settings;
        let layout = pdf::Layout {
            paper: xp::instructions_paper(s),
            per_page: usize::try_from(s.int(xp::INSTRUCTIONS_PER_PAGE_SETTING)).unwrap_or(1),
            beside: s.bool(xp::INSTRUCTIONS_BESIDE_SETTING),
            font: s.text(xp::INSTRUCTIONS_FONT_SETTING),
            size: s.dec(xp::INSTRUCTIONS_SIZE_SETTING).clamp(4.0, 72.0),
        };
        let project_path = self
            .project
            .as_ref()
            .ok_or("No project is open")?
            .path
            .clone();
        let out_dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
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
        let bytes = pdf::instructions(&title, &out, &layout, &mut res)?;
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Where step `step` is seen from in a picture of `size` pixels: all that its view shows
    /// is in it.
    fn step_camera(&self, step: &Object, size: (f64, f64)) -> Camera {
        let c = hi::camera(step).unwrap_or(self.view3d.camera);
        let view = self.view3d.size_px;
        let k = (f64::from(view.0) / size.0).max(f64::from(view.1) / size.1);
        Camera {
            scale: c.scale * k,
            ..c
        }
    }

    /// Makes the scene of one of `steps` whose picture is out of date: one in a frame, so
    /// that a long list does not hold the window up. True while there are more.
    fn update_step_pictures(&mut self, document: ObjectId, steps: &[ObjectId]) -> bool {
        let Ok(doc) = self.project_doc() else {
            return false;
        };
        let revision = doc.revision();
        let old =
            |p: &StepPictures, id: &ObjectId| p.made.get(id).is_none_or(|(r, _)| *r != revision);
        let mut waiting = steps
            .iter()
            .filter(|id| old(&self.harness_step_pictures, id));
        let Some(step) = waiting.next().copied() else {
            return false;
        };
        let more = waiting.next().is_some();
        let seen = hi::seen_in(doc, step);
        let meshes = self.harness_meshes_in(seen, document);
        let p = &mut self.harness_step_pictures;
        p.scenes += 1;
        let scene = Scene::new(meshes, Vec::new(), p.scenes);
        p.made.retain(|id, _| steps.contains(id));
        p.made.insert(step, (revision, Arc::new(scene)));
        more
    }
}

/// Registers the action.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError};
    r.register(
        ActionDef::new(
            "harness.instructions",
            "Work instructions",
            "Write the steps of a work instruction, each with its view of the 3D document",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.required_harness_document().map_err(ActionError::Failed)?;
            s.harness_instructions.get_or_insert_default();
            Ok(())
        },
    );
}

/// The panel section for document `document`: its scenarios, each opened in the window.
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    document: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    egui::CollapsingHeader::new(i.tr("Work instructions"))
        .id_salt(("harness_instructions", document))
        .show(ui, |ui| {
            for sc in hi::scenarios(doc, document) {
                if ui.link(with_progress(doc, sc)).clicked() {
                    let id = sc.id;
                    asks.push(Box::new(move |s: &mut AppState| {
                        let w = s.harness_instructions.get_or_insert_default();
                        w.open_scenario(Some(id));
                        Ok(())
                    }));
                }
            }
            if ui.button(i.tr("Edit…")).clicked() {
                asks.push(Box::new(|s: &mut AppState| {
                    s.harness_instructions.get_or_insert_default();
                    Ok(())
                }));
            }
        });
}

fn with_progress(doc: &Document, sc: &Object) -> String {
    let (done, all) = hi::progress(doc, sc.id);
    format!("{} ({done}/{all})", sc.text(hi::NAME_KEY))
}

impl InstructionsWindow {
    pub fn open_scenario(&mut self, id: Option<ObjectId>) {
        self.scenario = id;
        self.step = None;
        self.selected.clear();
    }

    /// What a command of the list acts on: the selected ones.
    fn chosen(&self, list: &[&Object]) -> Vec<ObjectId> {
        let ids = list.iter().map(|o| o.id);
        ids.filter(|id| self.selected.contains(id)).collect()
    }

    /// Forgets what the document no longer has.
    fn settle(&mut self, doc: &Document, document: ObjectId) {
        let scenarios = hi::scenarios(doc, document);
        if !self
            .scenario
            .is_some_and(|id| scenarios.iter().any(|s| s.id == id))
        {
            if self.scenario.is_some() {
                self.selected.clear();
            }
            self.scenario = None;
            self.step = None;
        }
        self.step = self.step.filter(|id| {
            doc.get(*id)
                .is_some_and(|s| s.parent.is_some() && s.parent == self.scenario)
        });
        self.selected.retain(|id| doc.get(*id).is_some());
    }

    fn click(&mut self, id: ObjectId, list: &[&Object], keys: egui::Modifiers) {
        let at = |id: ObjectId| list.iter().position(|o| o.id == id);
        if keys.command {
            if let Some(k) = self.selected.iter().position(|x| *x == id) {
                self.selected.remove(k);
            } else {
                self.selected.push(id);
            }
        } else if let Some((from, to)) = keys
            .shift
            .then(|| self.selected.first().and_then(|a| at(*a)).zip(at(id)))
            .flatten()
        {
            let first = self.selected[0];
            let range = &list[from.min(to)..=from.max(to)];
            self.selected = range.iter().map(|o| o.id).collect();
            // Where the range began stays its beginning for the next click.
            self.selected.retain(|x| *x != first);
            self.selected.insert(0, first);
        } else {
            self.selected = vec![id];
        }
    }
}

/// The window (HPRJ-068).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.harness_instructions.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut asks: Vec<Ask> = Vec::new();
    let mut open = true;
    let document = state.open_harness_document_id().filter(|id| {
        let d = state.project_doc().ok().and_then(|d| d.get(*id));
        d.and_then(seized_core::harness_project::kind)
            .is_some_and(|k| k.is_3d())
    });
    if let (Some(document), Ok(doc)) = (document, state.project_doc()) {
        w.settle(doc, document);
        let steps: Vec<ObjectId> = match (w.step, w.scenario) {
            (Some(step), _) => vec![step],
            (None, Some(sc)) => hi::steps(doc, sc).iter().map(|s| s.id).collect(),
            _ => Vec::new(),
        };
        if state.update_step_pictures(document, &steps) {
            ctx.request_repaint();
        }
    }
    egui::Window::new(i.tr("Work instructions"))
        .id(egui::Id::unique("harness_instructions"))
        .open(&mut open)
        .default_size([380.0, 620.0])
        .show(ctx, |ui| {
            let (Some(document), Ok(doc)) = (document, state.project_doc()) else {
                ui.label(i.tr("Open a workspace or workdesk first"));
                return;
            };
            match (
                w.scenario.and_then(|id| doc.get(id)),
                w.step.and_then(|id| doc.get(id)),
            ) {
                (Some(sc), Some(step)) => step_view(state, ui, &i, sc, step, &mut w, &mut asks),
                (Some(sc), None) => {
                    scenario_view(state, ui, &i, document, sc, &mut w, &mut asks);
                }
                _ => list_view(state, ui, &i, document, &mut w, &mut asks),
            }
            if let Some(m) = &w.message {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(m));
            }
        });
    if w.pdf.is_some()
        && let Some(document) = document
    {
        pdf_dialog(state, ctx, &i, document, &mut w, &mut asks);
    }
    if open {
        state.harness_instructions = Some(w);
    }
    for ask in asks {
        let done = ask(state);
        if let Some(w) = &mut state.harness_instructions {
            w.message = done.err();
        }
    }
}

/// An ask that changes the window as well.
fn with_window(
    f: impl FnOnce(&mut AppState, &mut InstructionsWindow) -> Result<(), String> + 'static,
) -> Ask {
    Box::new(|s: &mut AppState| {
        let Some(mut w) = s.harness_instructions.take() else {
            return Ok(());
        };
        let done = f(s, &mut w);
        s.harness_instructions = Some(w);
        done
    })
}

/// The commands lists of scenarios and of steps have alike, for `chosen` of the list.
fn list_commands(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    (document, scenario): (ObjectId, Option<ObjectId>),
    chosen: &[ObjectId],
    asks: &mut Vec<Ask>,
) {
    let any = !chosen.is_empty();
    let button = |ui: &mut egui::Ui, on: bool, t: &str| {
        ui.add_enabled(on, egui::Button::new(i.tr(t))).clicked()
    };
    let ids = chosen.to_vec();
    if button(ui, any, "Done") {
        let ids = ids.clone();
        let doc = state.project_doc().ok();
        // Clicked again it takes the marks off.
        let all = doc.is_some_and(|d| ids.iter().all(|id| d.get(*id).is_some_and(hi::is_done)));
        asks.push(Box::new(move |s: &mut AppState| {
            s.finish_instructions(&ids, !all)
        }));
    }
    if button(ui, any, "Reset") {
        let ids = ids.clone();
        asks.push(Box::new(move |s: &mut AppState| s.reset_instructions(&ids)));
    }
    if button(ui, any, "Copy") {
        let ids = ids.clone();
        asks.push(Box::new(move |s: &mut AppState| {
            s.copy_instructions(document, &ids)
        }));
    }
    let clip = state.harness_instructions_clip.as_ref();
    if button(
        ui,
        clip.is_some_and(|c| c.is_steps() == scenario.is_some()),
        "Paste",
    ) {
        asks.push(with_window(move |s, w| {
            w.selected = s.paste_instructions(document, scenario)?;
            Ok(())
        }));
    }
    if button(ui, any, "Delete") {
        asks.push(Box::new(move |s: &mut AppState| {
            s.delete_instructions(&ids)
        }));
    }
}

/// A scenario or step dragged in its list.
struct Dragged(ObjectId);

/// Row `k` of `list`, called `label`: a click selects it, a double click opens it, and
/// dragged onto another it is put there. True when it is to be opened.
fn row(
    ui: &mut egui::Ui,
    list: &[&Object],
    k: usize,
    label: String,
    w: &mut InstructionsWindow,
    asks: &mut Vec<Ask>,
) -> bool {
    let id = list[k].id;
    let button = egui::Button::selectable(w.selected.contains(&id), label)
        .sense(egui::Sense::click_and_drag());
    let r = ui.add(button);
    r.dnd_set_drag_payload(Dragged(id));
    let mine = |d: &Dragged| list.iter().any(|o| o.id == d.0);
    let below = ui
        .ctx()
        .pointer_interact_pos()
        .is_some_and(|p| p.y > r.rect.center().y);
    if r.dnd_hover_payload::<Dragged>().is_some_and(|d| mine(&d)) {
        let y = if below { r.rect.bottom() } else { r.rect.top() };
        let stroke = ui.visuals().selection.stroke;
        ui.painter().hline(r.rect.x_range(), y, stroke);
    }
    if let Some(d) = crate::widgets::dropped::<Dragged>(&r).filter(|d| mine(d)) {
        // A dragged one of the selection takes the others along.
        let ids = if w.selected.contains(&d.0) {
            w.chosen(list)
        } else {
            vec![d.0]
        };
        let place = k + usize::from(below);
        asks.push(Box::new(move |s: &mut AppState| {
            s.arrange_instructions(&ids, place)
        }));
    }
    if r.clicked() {
        w.click(id, list, ui.input(|x| x.modifiers));
    }
    r.double_clicked()
}

/// The scenarios of `document`.
fn list_view(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    document: ObjectId,
    w: &mut InstructionsWindow,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    let list = hi::scenarios(doc, document);
    let chosen = w.chosen(&list);
    let mut opened = None;
    ui.horizontal_wrapped(|ui| {
        let one = (chosen.len() == 1).then(|| chosen[0]);
        let button = egui::Button::new(i.tr("Open scenario"));
        if ui.add_enabled(one.is_some(), button).clicked() {
            opened = one;
        }
        list_commands(state, ui, i, (document, None), &chosen, asks);
        let button = egui::Button::new(i.tr("Export to PDF…"));
        if ui.add_enabled(!list.is_empty(), button).clicked() {
            w.pdf = Some(String::new());
        }
    });
    ui.separator();
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (k, sc) in list.iter().enumerate() {
                ui.horizontal(|ui| {
                    done_box(ui, i, sc, asks);
                    if row(ui, &list, k, with_progress(doc, sc), w, asks) {
                        opened = Some(sc.id);
                    }
                });
            }
            if crate::widgets::add_button(ui, i.tr("Add scenario"), true) {
                asks.push(with_window(move |s, w| {
                    w.selected = vec![s.add_instruction_scenario(document, "")?];
                    Ok(())
                }));
            }
        });
    if opened.is_some() {
        w.open_scenario(opened);
    }
}

/// The mark of a scenario or a step.
fn done_box(ui: &mut egui::Ui, i: &I18n, o: &Object, asks: &mut Vec<Ask>) {
    let (id, mut done) = (o.id, hi::is_done(o));
    let r = ui.checkbox(&mut done, "");
    let r = name_control(r, &format!("{}: {}", i.tr("Done"), o.text(hi::NAME_KEY)));
    if r.changed() {
        asks.push(Box::new(move |s: &mut AppState| {
            s.finish_instructions(&[id], done)
        }));
    }
}

/// The name of `o` as a field.
fn name_field(ui: &mut egui::Ui, i: &I18n, label: &str, o: &Object, asks: &mut Vec<Ask>) {
    let id = o.id;
    let l = ui.label(i.tr(label));
    let mut name = o.text(hi::NAME_KEY).to_string();
    let changed = crate::widgets::kept(ui, ("instruction_name", id), &mut name, |ui, t| {
        ui.add(text_field(t, 260.0)).labelled_by(l.id)
    });
    if changed {
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_instruction_value(id, hi::NAME_KEY, Value::Text(name))
        }));
    }
}

/// Scenario `sc`: its name, description and steps.
fn scenario_view(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    document: ObjectId,
    sc: &Object,
    w: &mut InstructionsWindow,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    let list = hi::steps(doc, sc.id);
    if ui.button(i.tr("Back to list")).clicked() {
        w.open_scenario(None);
        w.selected = vec![sc.id];
        return;
    }
    ui.horizontal(|ui| name_field(ui, i, "Name", sc, asks));
    ui.label(i.tr("Description"));
    details(ui, i, sc, 2, asks);
    let chosen = w.chosen(&list);
    let mut opened = None;
    ui.horizontal_wrapped(|ui| {
        let one = (chosen.len() == 1).then(|| chosen[0]);
        let on = one.is_some();
        let button =
            |ui: &mut egui::Ui, t: &str| ui.add_enabled(on, egui::Button::new(i.tr(t))).clicked();
        if button(ui, "Open step") {
            opened = one;
        }
        if button(ui, "Apply view")
            && let Some(id) = one
        {
            asks.push(Box::new(move |s: &mut AppState| {
                s.apply_instruction_step(id)
            }));
        }
        list_commands(state, ui, i, (document, Some(sc.id)), &chosen, asks);
    });
    ui.checkbox(&mut w.apply, i.tr("Apply view when changing steps"));
    ui.separator();
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (k, step) in list.iter().enumerate() {
                ui.horizontal(|ui| {
                    picture(state, ui, step, egui::vec2(96.0, 72.0));
                    done_box(ui, i, step, asks);
                    let label = format!("{}. {}", k + 1, step.text(hi::NAME_KEY));
                    if row(ui, &list, k, label, w, asks) {
                        opened = Some(step.id);
                    }
                });
            }
            if crate::widgets::add_button(ui, i.tr("Add step"), true) {
                let sc = sc.id;
                asks.push(with_window(move |s, w| {
                    w.selected = vec![s.add_instruction_step(sc, "")?];
                    Ok(())
                }));
            }
        });
    if let Some(id) = opened {
        open_step(id, w.apply, asks);
    }
}

/// Opens step `id`, with its view when `apply`.
fn open_step(id: ObjectId, apply: bool, asks: &mut Vec<Ask>) {
    asks.push(with_window(move |s, w| {
        w.step = Some(id);
        w.selected = vec![id];
        if apply {
            s.apply_instruction_step(id)?;
        }
        Ok(())
    }));
}

/// Step `step` of scenario `sc`.
fn step_view(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    sc: &Object,
    step: &Object,
    w: &mut InstructionsWindow,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    let list = hi::steps(doc, sc.id);
    let (id, sc) = (step.id, sc.id);
    let at = list.iter().position(|s| s.id == id).unwrap_or(0);
    ui.horizontal(|ui| {
        if ui.button(i.tr("Back to list")).clicked() {
            w.step = None;
        }
        let previous = egui::Button::new(i.tr("Previous step"));
        if ui.add_enabled(at > 0, previous).clicked() {
            open_step(list[at - 1].id, w.apply, asks);
        }
        match list.get(at + 1) {
            Some(next) => {
                if ui.button(i.tr("Next step")).clicked() {
                    open_step(next.id, w.apply, asks);
                }
            }
            None => {
                if ui.button(i.tr("Add step")).clicked() {
                    // It takes the view as it is: there is none to apply.
                    asks.push(with_window(move |s, w| {
                        let id = s.add_instruction_step(sc, "")?;
                        w.step = Some(id);
                        w.selected = vec![id];
                        Ok(())
                    }));
                }
            }
        }
        ui.label(format!("{} / {}", at + 1, list.len()));
    });
    ui.horizontal(|ui| name_field(ui, i, "Short description", step, asks));
    ui.label(i.tr("Details"));
    details(ui, i, step, 5, asks);
    ui.horizontal(|ui| {
        picture(state, ui, step, egui::vec2(160.0, 120.0));
        ui.vertical(|ui| {
            for (k, (key, label)) in hi::USE_KEYS.iter().zip(TOGGLES).enumerate() {
                let mut on = hi::uses(step, k);
                if ui.checkbox(&mut on, i.tr(label)).changed() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_instruction_value(id, key, Value::Bool(on))
                    }));
                }
            }
        });
    });
    let restore = "Restore saved states from this step";
    if ui.button(i.tr(restore)).clicked() {
        asks.push(Box::new(move |s: &mut AppState| {
            s.apply_instruction_step(id)
        }));
    }
    let replace = "Replace view in the step with current view";
    if ui.button(i.tr(replace)).clicked() {
        asks.push(Box::new(move |s: &mut AppState| {
            s.replace_instruction_view(id)
        }));
    }
    let done = hi::is_done(step);
    if ui
        .selectable_label(done, i.tr("Mark as finished"))
        .clicked()
    {
        asks.push(Box::new(move |s: &mut AppState| {
            s.finish_instructions(&[id], !done)
        }));
    }
}

/// What a button does to a text and the characters marked in it.
type Edit = fn(&str, usize, usize) -> (String, usize, usize);
type Look = fn(egui::RichText) -> egui::RichText;

/// The text of a scenario or step with the buttons for its look. While it is typed in, Undo
/// and Redo are the field's own.
fn details(ui: &mut egui::Ui, i: &I18n, o: &Object, rows: usize, asks: &mut Vec<Ask>) {
    let id = o.id;
    let field = egui::Id::unique(("instruction_details", id));
    let mut text = o.text(hi::DETAILS_KEY).to_string();
    let mut edit: Option<Edit> = None;
    ui.horizontal(|ui| {
        let marks: [(&str, &str, Look, Edit); 4] = [
            ("B", "Bold", egui::RichText::strong, |t, a, b| {
                rich::toggled(t, rich::BOLD, a, b)
            }),
            ("I", "Italic", egui::RichText::italics, |t, a, b| {
                rich::toggled(t, rich::ITALIC, a, b)
            }),
            ("U", "Underline", egui::RichText::underline, |t, a, b| {
                rich::toggled(t, rich::UNDERLINE, a, b)
            }),
            ("•", "List", egui::RichText::strong, rich::listed),
        ];
        for (sign, name, look, f) in marks {
            let r = ui.small_button(look(egui::RichText::new(sign)));
            if name_control(r, i.tr(name)).clicked() {
                edit = Some(f);
            }
        }
    });
    // The button takes the focus and the field then forgets what was marked in it.
    let before = egui::text_edit::TextEditState::load(ui.ctx(), field).unwrap_or_default();
    let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, width: f32| {
        ui.fonts_mut(|f| f.layout_job(styled(ui.visuals(), text.as_str(), width)))
    };
    let changed = crate::widgets::kept(ui, ("instruction_text", id), &mut text, |ui, t| {
        let r = ui.add(
            crate::widgets::multiline(t)
                .id(field)
                .return_key(egui::KeyboardShortcut::new(
                    egui::Modifiers::NONE,
                    egui::Key::Enter,
                ))
                .desired_rows(rows)
                .desired_width(f32::INFINITY)
                .layouter(&mut layouter),
        );
        if let Some(f) = edit {
            // The field goes on with the new text, so that its own Undo takes this back like
            // typing.
            let mut st = before;
            let end = t.chars().count();
            let (a, b) = st.cursor.char_range().map_or((end, end), |r| {
                (r.primary.index.0.min(end), r.secondary.index.0.min(end))
            });
            let (new, a, b) = f(t, a, b);
            *t = new;
            let range = [a, b].map(egui::text::CCursor::new);
            st.cursor
                .set_char_range(Some(egui::text::CCursorRange::two(range[0], range[1])));
            st.store(ui.ctx(), field);
            ui.memory_mut(|m| m.request_focus(field));
        }
        r.accessible_name(i.tr("Details"))
    });
    if changed {
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_instruction_value(id, hi::DETAILS_KEY, Value::Text(text))
        }));
    }
}

/// `text` with its looks shown and the marks that make them faint.
fn styled(v: &egui::Visuals, text: &str, width: f32) -> egui::text::LayoutJob {
    let font = egui::FontId::proportional(13.0);
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    let plain = |color| egui::TextFormat::simple(font.clone(), color);
    for (k, line) in text.split('\n').enumerate() {
        if k > 0 {
            job.append("\n", 0.0, plain(v.text_color()));
        }
        for s in rich::spans(line) {
            let color = match (s.mark, s.look.bold) {
                (true, _) => v.weak_text_color(),
                (false, true) => v.strong_text_color(),
                (false, false) => v.text_color(),
            };
            let mut f = plain(color);
            f.italics = s.look.italic && !s.mark;
            if s.look.underline && !s.mark {
                f.underline = egui::Stroke::new(1.0, color);
            }
            job.append(&line[s.bytes], 0.0, f);
        }
    }
    job
}

/// The picture of step `step`: its view, as the program last saw it.
fn picture(state: &AppState, ui: &mut egui::Ui, step: &Object, size: egui::Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let edge = ui.visuals().widgets.noninteractive.bg_stroke;
    if let Some((_, scene)) = state.harness_step_pictures.made.get(&step.id) {
        let px = rect.size() * ui.ctx().pixels_per_point();
        let camera = state.step_camera(step, (f64::from(px.x), f64::from(px.y)));
        let frame = Frame3d {
            key: egui::Id::unique(("harness_step_picture", step.id)),
            size_px: [px.x.round() as u32, px.y.round() as u32],
            quality: seized_core::view3d_settings::quality(&state.settings),
            depth: scene.depth(&camera),
            camera,
            background: crate::viewport3d::background(&state.settings),
            scene: scene.clone(),
        };
        let paint = eframe::egui_wgpu::Callback::new_paint_callback(rect, frame);
        ui.painter_at(rect).add(paint);
    }
    ui.painter()
        .rect_stroke(rect, 0.0, edge, egui::StrokeKind::Inside);
}

/// The dialog of the PDF: its file and how its pages look.
fn pdf_dialog(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    document: ObjectId,
    w: &mut InstructionsWindow,
    asks: &mut Vec<Ask>,
) {
    let Some(mut file) = w.pdf.take() else { return };
    let (mut open, mut export) = (true, false);
    let mut set: Vec<(&'static str, Value)> = Vec::new();
    let families = state.fonts.families().to_vec();
    let chosen: Vec<ObjectId> = state.project_doc().map_or(Vec::new(), |doc| {
        let list = hi::scenarios(doc, document);
        let chosen = w.chosen(&list);
        if chosen.is_empty() {
            list.iter().map(|s| s.id).collect()
        } else {
            chosen
        }
    });
    let s = &state.settings;
    egui::Window::new(i.tr("Export work instructions"))
        .id(egui::Id::unique("harness_instructions_pdf"))
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Grid::new("harness_instructions_pdf_grid").show(ui, |ui| {
                let l = ui.label(i.tr("PDF file"));
                ui.horizontal(|ui| {
                    ui.add(text_field(&mut file, 280.0)).labelled_by(l.id);
                    if ui.button(i.tr("Browse…")).clicked()
                        && let Some(f) = state.picker.save_file(
                            &state.projects_dir,
                            &format!("{}.pdf", i.tr("Work instructions")),
                            FileKind::Pdf,
                        )
                    {
                        file = f.display().to_string();
                    }
                });
                ui.end_row();
                let l = ui.label(i.tr("Paper of work instructions"));
                let mut paper = s.text(xp::INSTRUCTIONS_PAPER_SETTING);
                let before = paper.clone();
                egui::ComboBox::from_id_salt("harness_instructions_paper")
                    .selected_text(i.tr(&before))
                    .show_ui(ui, |ui| {
                        for p in xp::PAPERS {
                            ui.selectable_value(&mut paper, p.to_string(), i.tr(p));
                        }
                    })
                    .response
                    .labelled_by(l.id);
                if paper != before {
                    set.push((xp::INSTRUCTIONS_PAPER_SETTING, Value::Text(paper)));
                }
                ui.end_row();
                let l = ui.label(i.tr("Steps on a page"));
                let mut n = s.int(xp::INSTRUCTIONS_PER_PAGE_SETTING);
                let r = ui.add(egui::DragValue::new(&mut n).range(1..=6));
                if r.labelled_by(l.id).changed() {
                    set.push((xp::INSTRUCTIONS_PER_PAGE_SETTING, Value::Int(n)));
                }
                ui.end_row();
                let l = ui.label(i.tr("Font of work instructions"));
                let mut font = s.text(xp::INSTRUCTIONS_FONT_SETTING);
                let before = font.clone();
                let builtin = i.tr("Built-in font");
                let shown = if font.is_empty() { builtin } else { &before };
                egui::ComboBox::from_id_salt("harness_instructions_font")
                    .selected_text(shown)
                    .height(400.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut font, String::new(), builtin);
                        for f in &families {
                            ui.selectable_value(&mut font, f.clone(), f);
                        }
                    })
                    .response
                    .labelled_by(l.id);
                if font != before {
                    set.push((xp::INSTRUCTIONS_FONT_SETTING, Value::Text(font)));
                }
                ui.end_row();
                let l = ui.label(i.tr("Text size of work instructions (pt)"));
                let mut size = s.dec(xp::INSTRUCTIONS_SIZE_SETTING);
                let r = ui.add(egui::DragValue::new(&mut size).range(4.0..=72.0));
                if r.labelled_by(l.id).changed() {
                    set.push((xp::INSTRUCTIONS_SIZE_SETTING, Value::Dec(size)));
                }
                ui.end_row();
            });
            for (key, label) in [
                (
                    xp::INSTRUCTIONS_LANDSCAPE_SETTING,
                    "Work instructions in landscape",
                ),
                (xp::INSTRUCTIONS_BESIDE_SETTING, "Picture beside the text"),
            ] {
                let mut on = s.bool(key);
                if ui.checkbox(&mut on, i.tr(label)).changed() {
                    set.push((key, Value::Bool(on)));
                }
            }
            ui.label(format!("{}: {}", i.tr("Scenarios"), chosen.len()));
            let button = egui::Button::new(i.tr("Export"));
            export = ui
                .add_enabled(!file.trim().is_empty() && !chosen.is_empty(), button)
                .clicked();
        });
    for (key, v) in set {
        if let Err(e) = state.set_setting(key, v) {
            w.message = Some(e);
        }
    }
    if export {
        let to = Path::new(file.trim()).to_path_buf();
        asks.push(with_window(move |s, w| {
            s.export_instruction_pdf(document, &chosen, &to)?;
            s.status = format!("{}: {}", s.i18n.tr("Exported"), to.display());
            w.pdf = None;
            Ok(())
        }));
    }
    if open {
        w.pdf = Some(file);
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
        s.finish_instructions(&[first], true).unwrap();
        assert_eq!(hi::progress(s.project_doc().unwrap(), sc), (1, 2));
        let before = s.project_doc().unwrap().clone();
        let undo = s.session().unwrap().history.mark();
        let file = tmp.path().join("assembly.pdf");
        s.export_instruction_pdf(ws, &[sc], &file).unwrap();
        let pdf = lopdf::Document::load(&file).unwrap();
        assert_eq!(pdf.get_pages().len(), 2);
        assert_eq!(*s.project_doc().unwrap(), before);
        assert_eq!(s.session().unwrap().history.mark(), undo);
        s.reset_instructions(&[sc]).unwrap();
        assert_eq!(hi::progress(s.project_doc().unwrap(), sc), (0, 2));
        s.delete_instructions(&[sc]).unwrap();
        assert!(hi::scenarios(s.project_doc().unwrap(), ws).is_empty());
    }
}
