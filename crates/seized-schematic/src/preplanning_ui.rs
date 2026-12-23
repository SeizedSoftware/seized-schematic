//! Pre-planning in the application (T7.24, ADR-0113; spec PRE-001…006): the pre-planning
//! navigator with its segment tree, the segment properties (structure identifiers with
//! their complete values, the product aspect counter) and the Configure segment
//! definitions dialog.

use eframe::egui;
use seized_core::command::Change;
use seized_core::identifier::{Block, DEVICE_BLOCKS};
use seized_core::object::ObjectId;
use seized_core::segments::{self as sg, Basic};
use seized_core::value::{MlText, Value};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The segment tab (PRE-002, PRE-003) as edited.
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentDialog {
    pub id: ObjectId,
    pub designation: String,
    pub description: String,
    pub technical: String,
    /// The visible identifier component per block, in [`DEVICE_BLOCKS`] order.
    pub components: Vec<String>,
    pub tab: crate::planning_ui::SegTab,
    /// The planning object tabs (PRE-013…016).
    pub data: crate::planning_ui::PlanningEdit,
    /// PRE-007: a PCT loop's or loop function's designation components; the designation is
    /// composed from them.
    pub pct: Option<PctFields>,
}

/// The designation group of the PCT loop tab (PRE-007).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PctFields {
    pub facility: String,
    pub measurand: String,
    /// Processing function letters, comma-separated.
    pub processing: String,
    pub number: String,
}

impl AppState {
    fn preplanning_step(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// PRE-005: a project opened writable without segment definitions gets the built-in
    /// ones.
    pub(crate) fn ensure_segment_definitions(&mut self) {
        if !self.can_edit() {
            return;
        }
        let Some(p) = self.project.as_mut() else {
            return;
        };
        let changes = sg::ensure_builtin(&p.session.doc, p.root);
        if !changes.is_empty() {
            let _ = p.session.commit_system("Segment definitions", changes);
        }
    }

    /// Opens segment `id`'s tab.
    pub fn open_segment(&mut self, id: ObjectId) {
        let Some(o) = self.session().and_then(|s| s.doc.get(id)) else {
            return;
        };
        let ml = |k: &str| match o.get(k) {
            Some(Value::MlText(m)) => m.get(&self.lang, &self.lang).unwrap_or("").to_string(),
            Some(Value::Text(t)) => t.clone(),
            _ => String::new(),
        };
        let d = SegmentDialog {
            id,
            designation: o.text(sg::DESIGNATION_KEY).to_string(),
            description: ml(sg::DESCRIPTION_KEY),
            technical: ml(sg::TECHNICAL_KEY),
            components: DEVICE_BLOCKS
                .iter()
                .map(|b| o.text(sg::component_key(*b)).to_string())
                .collect(),
            tab: Default::default(),
            data: self.planning_edit(id),
            pct: {
                let doc = &self.session().expect("checked above").doc;
                (seized_core::pct::is_loop(doc, o) || seized_core::pct::is_loop_function(doc, o))
                    .then(|| PctFields {
                        facility: o.text(seized_core::pct::FACILITY_KEY).to_string(),
                        measurand: o.text(seized_core::pct::MEASURAND_KEY).to_string(),
                        processing: o.text(seized_core::pct::PROCESSING_KEY).to_string(),
                        number: o.text(seized_core::pct::NUMBER_KEY).to_string(),
                    })
            },
        };
        self.dialog = Some(Dialog::Segment(d));
    }

    /// The segment tab's OK.
    pub fn apply_segment(&mut self, d: &SegmentDialog) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(d.id).ok_or("No such segment")?;
        let mut changes = Vec::new();
        let mut text = |k: &str, v: &str| {
            if o.text(k) != v {
                changes.push(Change::set(d.id, k, Value::Text(v.to_string())));
            }
        };
        match &d.pct {
            // PRE-007: the designation follows the components.
            Some(p) => {
                use seized_core::pct;
                let mut probe = o.clone();
                for (k, v) in [
                    (pct::FACILITY_KEY, &p.facility),
                    (pct::MEASURAND_KEY, &p.measurand),
                    (pct::PROCESSING_KEY, &p.processing),
                    (pct::NUMBER_KEY, &p.number),
                ] {
                    text(k, v.trim());
                    probe
                        .props
                        .insert_raw(k, 0, Value::Text(v.trim().to_string()));
                }
                text(sg::DESIGNATION_KEY, &pct::compose(doc, &probe));
            }
            None => text(sg::DESIGNATION_KEY, d.designation.trim()),
        }
        for (b, v) in DEVICE_BLOCKS.iter().zip(&d.components) {
            let v = v.trim();
            // PRE-002: one identifier per field, no separators.
            if v.trim_start_matches('>').contains(['.', ' ']) {
                return Err(format!(
                    "{}: enter one identifier, without separators",
                    b.label()
                ));
            }
            text(sg::component_key(*b), v);
        }
        let lang = self.lang.clone();
        for (k, v) in [
            (sg::DESCRIPTION_KEY, &d.description),
            (sg::TECHNICAL_KEY, &d.technical),
        ] {
            let mut m = match o.get(k) {
                Some(Value::MlText(m)) => m.clone(),
                _ => MlText::new(),
            };
            if m.get(&lang, &lang).unwrap_or("") != v.trim() {
                m.set(lang.clone(), v.trim());
                changes.push(Change::set(d.id, k, Value::MlText(m)));
            }
        }
        changes.extend(self.planning_changes(doc, d.id, &d.data)?);
        self.preplanning_step("Segment properties", changes)
    }

    /// "Determine new counter" in the segment tab (PRE-003).
    pub fn segment_counter(&self, d: &mut SegmentDialog) {
        let Some(o) = self.session().and_then(|s| s.doc.get(d.id).map(|o| (s, o))) else {
            return;
        };
        let (s, o) = o;
        let mut probe = o.clone();
        let k = DEVICE_BLOCKS
            .iter()
            .position(|b| *b == Block::Device)
            .unwrap_or(0);
        probe.props.insert_raw(
            sg::component_key(Block::Device),
            0,
            Value::Text(d.components[k].clone()),
        );
        d.components[k] = sg::new_counter(&s.doc, &probe);
    }
}

impl AppState {
    /// OK in the delete planning objects dialog (PRE-054).
    pub fn apply_planning_deletion(
        &mut self,
        rows: &[seized_core::segment_graphics::DeleteRow],
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = seized_core::segment_graphics::delete_superfluous(doc, rows);
        self.preplanning_step("Delete planning objects", changes)
    }
}

/// The delete planning objects dialog (PRE-054): each segment a variant exchange left
/// without placement, delete or none, and where else it is used.
pub fn planning_deletion_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut rows) = state.planning_deletion.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new(i.tr("Delete planning objects"))
        .collapsible(false)
        .show(ctx, |ui| {
            egui::Grid::new("planning_deletion")
                .striped(true)
                .num_columns(5)
                .show(ui, |ui| {
                    for h in [
                        "Designation",
                        "Action",
                        "Graphical pre-planning",
                        "P&I diagram",
                        "Detailed planning",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (k, r) in rows.iter_mut().enumerate() {
                        ui.label(&r.designation);
                        egui::ComboBox::from_id_salt(("planning_deletion", k))
                            .selected_text(i.tr(if r.delete { "Delete" } else { "None" }))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut r.delete, true, i.tr("Delete"));
                                ui.selectable_value(&mut r.delete, false, i.tr("None"));
                            });
                        for on in [r.pre_planning, r.pandi, r.detailed] {
                            ui.label(if on { "x" } else { "" });
                        }
                        ui.end_row();
                    }
                });
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if ok {
        if let Err(e) = state.apply_planning_deletion(&rows) {
            state.status = e;
        }
        return;
    }
    if !cancel {
        state.planning_deletion = Some(rows);
    }
}

/// The segment tab; true when it closes.
pub fn segment_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SegmentDialog,
) -> bool {
    let syntax = state.completion().syntax.clone();
    let info = state.session().and_then(|s| {
        let o = s.doc.get(d.id)?;
        Some((
            sg::full_designation(&s.doc, o),
            DEVICE_BLOCKS
                .iter()
                .map(|b| sg::complete(&s.doc, o, *b, &syntax))
                .collect::<Vec<_>>(),
            sg::basic_of(&s.doc, o),
        ))
    });
    let Some((full, complete, basic)) = info else {
        return true;
    };
    // PRE-013…016: the planning object's tabs; documents and pages for every segment.
    {
        use crate::planning_ui::SegTab;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut d.tab, SegTab::Segment, i.tr("Segment"));
            if basic != Some(Basic::StructureSegment) {
                ui.selectable_value(&mut d.tab, SegTab::Plc, i.tr("PLC"));
            }
            ui.selectable_value(&mut d.tab, SegTab::Documents, i.tr("Documents / pages"));
            if basic == Some(Basic::PlanningObject) {
                ui.selectable_value(&mut d.tab, SegTab::Macro, i.tr("Macro"));
                ui.selectable_value(&mut d.tab, SegTab::Templates, i.tr("Function templates"));
            }
        });
        ui.separator();
        let id = d.id;
        match d.tab {
            SegTab::Segment => {}
            SegTab::Plc => crate::planning_ui::plc_tab(state, ui, i, id, &mut d.data),
            SegTab::Documents => crate::planning_ui::documents_tab(state, ui, i, &mut d.data),
            SegTab::Macro => crate::planning_ui::macro_tab(ui, i, &mut d.data),
            SegTab::Templates => crate::planning_ui::templates_tab(state, ui, i, id, &mut d.data),
        }
    }
    if d.tab != crate::planning_ui::SegTab::Segment {
        let mut done = false;
        ui.horizontal(|ui| {
            if ui.button(i.tr("OK")).clicked() {
                match state.apply_segment(d) {
                    Ok(()) => done = true,
                    Err(e) => state.status = e,
                }
            }
            if ui.button(i.tr("Cancel")).clicked() {
                done = true;
            }
        });
        return done;
    }
    let measurands: Vec<seized_core::pct::Identifier> =
        seized_core::pct::identifiers(&state.settings.text(seized_core::pct::MEASURANDS_SETTING));
    let processing: Vec<seized_core::pct::Identifier> =
        seized_core::pct::identifiers(&state.settings.text(seized_core::pct::PROCESSING_SETTING));
    egui::Grid::new("segment_tab")
        .num_columns(2)
        .show(ui, |ui| {
            match &mut d.pct {
                // PRE-007, PRE-039: the designation group; the designation is composed.
                Some(p) => {
                    let l = ui.label(i.tr("Technical facility"));
                    ui.text_edit_singleline(&mut p.facility).labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Measurand"));
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut p.measurand).labelled_by(l.id);
                        egui::ComboBox::from_id_salt("pct_measurand")
                            .selected_text("")
                            .show_ui(ui, |ui| {
                                for m in &measurands {
                                    let label = format!("{} {}", m.identifier, m.description);
                                    if ui
                                        .selectable_label(p.measurand == m.identifier, label)
                                        .clicked()
                                    {
                                        p.measurand.clone_from(&m.identifier);
                                    }
                                }
                            });
                    });
                    ui.end_row();
                    let l = ui.label(i.tr("Processing function"));
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut p.processing).labelled_by(l.id);
                        egui::ComboBox::from_id_salt("pct_processing")
                            .selected_text("")
                            .show_ui(ui, |ui| {
                                // Several may be chosen: a click adds or removes a letter.
                                let mut chosen: Vec<String> = p
                                    .processing
                                    .split(',')
                                    .map(|x| x.trim().to_string())
                                    .filter(|x| !x.is_empty())
                                    .collect();
                                for f in &processing {
                                    let on = chosen.contains(&f.identifier);
                                    let label = format!("{} {}", f.identifier, f.description);
                                    if ui.selectable_label(on, label).clicked() {
                                        if on {
                                            chosen.retain(|x| *x != f.identifier);
                                        } else {
                                            chosen.push(f.identifier.clone());
                                        }
                                        p.processing = chosen.join(", ");
                                    }
                                }
                            });
                    });
                    ui.end_row();
                    let l = ui.label(i.tr("Number"));
                    ui.text_edit_singleline(&mut p.number).labelled_by(l.id);
                    ui.end_row();
                }
                None => {
                    let l = ui.label(i.tr("Designation"));
                    ui.text_edit_singleline(&mut d.designation)
                        .labelled_by(l.id);
                    ui.end_row();
                }
            }
            ui.label(i.tr("Full designation"));
            ui.label(full);
            ui.end_row();
            let l = ui.label(i.tr("Description"));
            ui.text_edit_singleline(&mut d.description)
                .labelled_by(l.id);
            ui.end_row();
            if basic == Some(Basic::PlanningObject) {
                let l = ui.label(i.tr("Technical description"));
                ui.add(crate::widgets::multiline(&mut d.technical))
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
    ui.separator();
    let mut counter = false;
    egui::Grid::new("segment_identifiers")
        .striped(true)
        .num_columns(3)
        .show(ui, |ui| {
            for h in ["Structure", "Visible", "Complete"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (k, b) in DEVICE_BLOCKS.iter().enumerate() {
                ui.label(format!("{} {}", syntax.sign(*b), i.tr(b.label())));
                ui.text_edit_singleline(&mut d.components[k]);
                ui.label(&complete[k]);
                ui.end_row();
            }
        });
    if basic == Some(Basic::PlanningObject) {
        counter = ui.button(i.tr("Determine new counter")).clicked();
    }
    if counter {
        state.segment_counter(d);
    }
    let mut done = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("OK")).clicked() {
            match state.apply_segment(d) {
                Ok(()) => done = true,
                Err(e) => state.status = e,
            }
        }
        if ui.button(i.tr("Cancel")).clicked() {
            done = true;
        }
    });
    done
}

impl AppState {
    /// PRE-060: the unplaced functions connected to the selected placed function, placed in
    /// a row to its right with their definitions' first symbols; how many were placed.
    pub fn place_connected_functions(&mut self) -> Result<usize, String> {
        let (f, page) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let f = self
                .element_selection
                .ids
                .iter()
                .copied()
                .find(|id| {
                    doc.get(*id).is_some_and(|o| {
                        o.class == seized_core::function::CLASS
                            && seized_core::function::Function(o).is_placed(doc)
                    })
                })
                .ok_or("Select a placed function")?;
            (f, doc.get(f).and_then(|o| o.parent).ok_or("not placed")?)
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let at = doc
            .get(f)
            .and_then(seized_core::component::insertion_point)
            .unwrap_or_default();
        let neighbours = seized_core::unplaced::unplaced_neighbours(doc, f);
        let mut placed = 0;
        for (k, id) in neighbours.into_iter().enumerate() {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let definition = doc
                .get(id)
                .map(|o| {
                    seized_core::function::Function(o)
                        .definition_key()
                        .to_string()
                })
                .unwrap_or_default();
            let Some((library, number)) = self.symbol_for_definition(&definition) else {
                continue;
            };
            let to = seized_geom::Point::new(at.x + 30.0 * (k as f64 + 1.0), at.y);
            self.place_existing(
                page,
                id,
                to,
                &library,
                number,
                seized_core::symbol::VariantName::A,
            )?;
            placed += 1;
        }
        Ok(placed)
    }

    /// A click of the connection planning object tool (PRE-009): the first inside the
    /// source box, the next ones points, one inside another box the end.
    pub(crate) fn connection_object_pick(
        &mut self,
        page: ObjectId,
        p: seized_geom::Point,
    ) -> Result<(), String> {
        let crate::tools::Tool::ConnectionObjectLine { cable, points } = self.tools.active.clone()
        else {
            return Ok(());
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let dot = seized_geom::Shape::Rectangle {
            corner: seized_geom::Point::new(p.x - 0.01, p.y - 0.01),
            width: 0.02,
            height: 0.02,
            angle: 0.0,
        };
        let inside = seized_core::segment_graphics::container(doc, page, &dot, None)
            .and_then(seized_core::segment_graphics::segment_of);
        let start = points.first().and_then(|q| {
            let d = seized_geom::Shape::Rectangle {
                corner: seized_geom::Point::new(q.x - 0.01, q.y - 0.01),
                width: 0.02,
                height: 0.02,
                angle: 0.0,
            };
            seized_core::segment_graphics::container(doc, page, &d, None)
                .and_then(seized_core::segment_graphics::segment_of)
        });
        if points.is_empty() && inside.is_none() {
            return Err("Click inside the source segment's box".into());
        }
        let mut points = points;
        points.push(p);
        let ends = points.len() > 1 && inside.is_some() && inside != start;
        if !ends {
            self.tools.on_page(page);
            if let crate::tools::Tool::ConnectionObjectLine { points: pts, .. } =
                &mut self.tools.active
            {
                *pts = points;
            }
            return Ok(());
        }
        let basic = if cable {
            Basic::CablePlanningObject
        } else {
            Basic::PipingPlanningObject
        };
        let (id, changes) =
            seized_core::segment_graphics::new_line(doc, page, points, &basic.builtin_name(), "")?;
        let label = self
            .i18n
            .tr("Insert connection planning object")
            .to_string();
        self.commit_on_page(page, label, changes)?;
        self.tools.cancel();
        self.open_segment(id);
        Ok(())
    }

    /// PRE-009 Exchange source and target of connection planning object `id`.
    pub fn exchange_segment_ends(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = seized_core::segment_graphics::exchange(doc, id);
        self.preplanning_step("Exchange source and target", changes)
    }

    /// Whether `page` is a pre-planning page (PRE-022).
    /// Whether `page` is a P&I diagram page.
    pub fn is_pid_page(&self, page: ObjectId) -> bool {
        self.session()
            .and_then(|s| s.doc.get(page))
            .is_some_and(|p| {
                seized_core::page::PageRef(p).page_type()
                    == seized_core::PageType::ProcessInstrumentation
            })
    }

    /// Whether segments are placed as boxes on `page`: pre-planning and P&I pages
    /// (PRE-022, PRE-044, PRE-045).
    pub fn is_segment_page(&self, page: ObjectId) -> bool {
        self.session()
            .and_then(|s| s.doc.get(page))
            .is_some_and(|p| {
                matches!(
                    seized_core::page::PageRef(p).page_type(),
                    seized_core::PageType::PrePlanning
                        | seized_core::PageType::ProcessInstrumentation
                )
            })
    }

    /// PRE-022 Place: segment `id` drawn as a box from two corners.
    pub fn start_segment_box(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the segment no longer exists")?;
        let kind = if sg::basic_of(doc, o) == Some(sg::Basic::PlanningObject) {
            crate::tools::BoxKind::PrePlanningObject
        } else {
            crate::tools::BoxKind::PrePlanningStructure
        };
        self.start_tool(crate::tools::Tool::PlaceBox {
            kind,
            first: None,
            existing: Some(id),
        });
        Ok(())
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError};
    r.register(
        ActionDef::new(
            "data.preplanning_navigator",
            "Pre-planning",
            "Open the pre-planning navigator: the segment tree of the project",
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Preplanning);
            Ok(())
        },
    );
    r.enabled_when("data.preplanning_navigator", AppState::has_project);
    r.register(
        ActionDef::new(
            "data.segment_definitions",
            "Segment definitions…",
            "Create, edit, delete, import and export the project's segment definitions",
        ),
        |s: &mut AppState, _| s.open_segment_definitions().map_err(ActionError::Failed),
    );
    r.enabled_when("data.segment_definitions", AppState::can_edit);
    r.register(
        ActionDef::new(
            "insert.connected_functions",
            "Connected functions",
            "Place the unplaced functions connected to the selected function beside it",
        ),
        |s: &mut AppState, c| {
            let n = s.place_connected_functions().map_err(ActionError::Failed)?;
            c.set(seized_core::action::RESULT, n.to_string());
            Ok(())
        },
    );
    r.enabled_when("insert.connected_functions", AppState::can_edit);
    for (id, label, description, cable) in [
        (
            "insert.piping_planning_object",
            "Piping planning object",
            "Draw a piping planning object from one segment box to another on a pre-planning page",
            false,
        ),
        (
            "insert.cable_planning_object",
            "Cable planning object",
            "Draw a cable planning object from one segment box to another on a pre-planning page",
            true,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description).channels(crate::actions::NOT_ON_RIBBON),
            move |s: &mut AppState, _| {
                s.start_tool(crate::tools::Tool::ConnectionObjectLine {
                    cable,
                    points: Vec::new(),
                });
                Ok(())
            },
        );
        r.enabled_when(id, AppState::can_edit);
    }
    // PRE-022: drawing segment boxes on pre-planning pages.
    for (id, label, description, kind) in [
        (
            "insert.structure_segment_box",
            "Structure segment box",
            "Draw a structure segment as a box on a pre-planning page: it goes below the box around it",
            crate::tools::BoxKind::PrePlanningStructure,
        ),
        (
            "insert.planning_object_box",
            "Planning object box",
            "Draw a planning object as a box on a pre-planning page: it goes below the box around it",
            crate::tools::BoxKind::PrePlanningObject,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description),
            move |s: &mut AppState, _| {
                s.start_tool(crate::tools::Tool::PlaceBox {
                    kind,
                    first: None,
                    existing: None,
                });
                Ok(())
            },
        );
        r.enabled_when(id, AppState::can_edit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::segment_nav_ui::NewSegment;
    use seized_core::format::Choice;

    #[test]
    fn a_pct_loop_from_the_app() {
        // PRE-007 through the loop tab: the designation follows the components; PRE-039:
        // the measurand list reaches the settings; PRE-040: Number PCT loops.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.settings
            .set(
                seized_core::pct::MEASURANDS_SETTING,
                Value::Text(seized_core::pct::identifiers_text(&[
                    seized_core::pct::Identifier {
                        identifier: "T".into(),
                        description: "Temperature".into(),
                    },
                ])),
            )
            .unwrap();
        let area = s
            .create_segment(&NewSegment {
                parent: None,
                definition: Basic::StructureSegment.builtin_name(),
                designation: "A1".into(),
            })
            .unwrap();
        let mut loops = Vec::new();
        for _ in 0..2 {
            let l = s
                .create_segment(&NewSegment {
                    parent: Some(area),
                    definition: Basic::PctLoop.builtin_name(),
                    designation: String::new(),
                })
                .unwrap();
            s.open_segment(l);
            let Some(Dialog::Segment(mut d)) = s.dialog.take() else {
                panic!("the segment tab");
            };
            let p = d.pct.as_mut().expect("a loop has the designation group");
            p.measurand = "T".into();
            p.processing = "I, C".into();
            s.apply_segment(&d).unwrap();
            loops.push(l);
        }
        let n = s.number_pct_loops(&[area]).unwrap();
        assert_eq!(n, 2);
        let doc = &s.session().unwrap().doc;
        let names: Vec<String> = loops
            .iter()
            .map(|l| doc.get(*l).unwrap().text(sg::DESIGNATION_KEY).to_string())
            .collect();
        assert_eq!(names, ["T 1 IC", "T 2 IC"]);
        let measurands =
            seized_core::pct::identifiers(&s.settings.text(seized_core::pct::MEASURANDS_SETTING));
        assert_eq!(measurands[0].identifier, "T");
    }

    #[test]
    fn the_segment_tree_from_the_app() {
        // PRE-005: a new project has the nine definitions; PRE-002: "A1" below "B"; PRE-003:
        // counters; PRE-006: a user definition by name.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(sg::definitions(doc).len(), 9);
        let root = s.project.as_ref().unwrap().root;
        let structure = Basic::StructureSegment.builtin_name();
        assert!(s.definitions_below(root).contains(&structure));
        assert!(
            !s.definitions_below(root)
                .contains(&Basic::PlanningObject.builtin_name())
        );
        let b = s
            .create_segment(&NewSegment {
                parent: None,
                definition: structure.clone(),
                designation: "Plant".into(),
            })
            .unwrap();
        let a1 = s
            .create_segment(&NewSegment {
                parent: Some(b),
                definition: structure.clone(),
                designation: "Area".into(),
            })
            .unwrap();
        for (id, v) in [(b, "B"), (a1, "A1")] {
            s.open_segment(id);
            let Some(Dialog::Segment(mut d)) = s.dialog.take() else {
                panic!("the tab")
            };
            let k = DEVICE_BLOCKS
                .iter()
                .position(|x| *x == Block::FunctionDesignation)
                .unwrap();
            d.components[k] = v.into();
            s.apply_segment(&d).unwrap();
        }
        let doc = &s.session().unwrap().doc;
        let syntax = s.completion().syntax.clone();
        assert_eq!(
            sg::complete(
                doc,
                doc.get(a1).unwrap(),
                Block::FunctionDesignation,
                &syntax
            ),
            "B.A1"
        );
        // Two pumps: M1, M2.
        let mut pumps = Vec::new();
        for n in 0..2 {
            let p = s
                .create_segment(&NewSegment {
                    parent: Some(a1),
                    definition: Basic::PlanningObject.builtin_name(),
                    designation: format!("Pump {n}"),
                })
                .unwrap();
            s.open_segment(p);
            let Some(Dialog::Segment(mut d)) = s.dialog.take() else {
                panic!("the tab")
            };
            let k = DEVICE_BLOCKS
                .iter()
                .position(|x| *x == Block::Device)
                .unwrap();
            d.components[k] = "M".into();
            d.technical = "5.5 kW".into();
            s.segment_counter(&mut d);
            s.apply_segment(&d).unwrap();
            pumps.push(p);
        }
        let doc = &s.session().unwrap().doc;
        let key = sg::component_key(Block::Device);
        assert_eq!(doc.get(pumps[0]).unwrap().text(key), "M1");
        assert_eq!(doc.get(pumps[1]).unwrap().text(key), "M2");
        assert!(
            s.definitions_below(pumps[0])
                .iter()
                .all(|d| *d != structure),
            "PRE-002"
        );
    }

    #[test]
    fn boxes_drawn_on_a_pre_planning_page_nest_their_segments() {
        // PRE-022 acceptance through the app's box tool: a box drawn inside another becomes
        // its child; Place draws an existing segment's box.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::PrePlanning, "", "", "")
            .unwrap();
        let rect = |x: f64, y: f64, w: f64, h: f64| seized_geom::Shape::Rectangle {
            corner: seized_geom::pt(x, y),
            width: w,
            height: h,
            angle: 0.0,
        };
        s.insert_box(
            page,
            crate::tools::BoxKind::PrePlanningStructure,
            rect(10.0, 10.0, 200.0, 120.0),
        )
        .unwrap();
        s.insert_box(
            page,
            crate::tools::BoxKind::PrePlanningObject,
            rect(20.0, 20.0, 40.0, 20.0),
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let segs: Vec<&seized_core::object::Object> = doc.of_class(sg::CLASS).collect();
        assert_eq!(segs.len(), 2);
        let object = segs
            .iter()
            .find(|o| sg::basic_of(doc, o) == Some(Basic::PlanningObject))
            .unwrap();
        let structure = segs
            .iter()
            .find(|o| sg::basic_of(doc, o) == Some(Basic::StructureSegment))
            .unwrap();
        assert_eq!(object.parent, Some(structure.id));
        let id = object.id;
        // A further placement of it elsewhere.
        s.start_segment_box(id).unwrap();
        s.place_existing_box(page, id, rect(300.0, 10.0, 40.0, 20.0))
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            seized_core::segment_graphics::placements_of(doc, id).len(),
            2
        );
    }

    #[test]
    fn a_loop_placed_on_a_pid_page_shows_its_matrix_symbol() {
        // PRE-044 acceptance through Place: PCT type "PLC / control room" draws the matrix
        // cell's instrument, a diamond in a square with a line across, on a P&I page.
        use seized_core::pct;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page(
                "1",
                seized_core::PageType::ProcessInstrumentation,
                "",
                "",
                "",
            )
            .unwrap();
        assert!(s.is_segment_page(page));
        let area = s
            .create_segment(&NewSegment {
                parent: None,
                definition: Basic::StructureSegment.builtin_name(),
                designation: "A".into(),
            })
            .unwrap();
        let l = s
            .create_segment(&NewSegment {
                parent: Some(area),
                definition: Basic::PctLoop.builtin_name(),
                designation: "T 1".into(),
            })
            .unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "type",
                vec![
                    Change::set(
                        l,
                        pct::IMPLEMENTATION_KEY,
                        Value::Int(pct::Implementation::Plc.code()),
                    ),
                    Change::set(l, pct::SITE_KEY, Value::Int(pct::Site::ControlRoom.code())),
                ],
            )
            .unwrap();
        s.selected_page = Some(page);
        s.place_preplanned(l).unwrap();
        let rect = seized_geom::Shape::Rectangle {
            corner: seized_geom::pt(50.0, 50.0),
            width: 20.0,
            height: 20.0,
            angle: 0.0,
        };
        s.place_existing_box(page, l, rect).unwrap();
        let content = s.page_content(page).unwrap();
        let diamonds = content
            .items
            .iter()
            .filter(|it| {
                matches!(&it.shape, seized_geom::Shape::Polyline { points, closed: true, .. } if points.len() == 4)
            })
            .count();
        let lines = content
            .items
            .iter()
            .filter(|it| matches!(it.shape, seized_geom::Shape::Line { .. }))
            .count();
        assert_eq!(diamonds, 1, "the PLC diamond");
        assert_eq!(lines, 1, "the control room line");
        // PRE-042: the loop's colour reaches its instrument.
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "colour",
                vec![Change::set(
                    l,
                    seized_core::segment_graphics::COLOR_KEY,
                    Value::Int(5),
                )],
            )
            .unwrap();
        let content = s.page_content(page).unwrap();
        assert!(
            content
                .items
                .iter()
                .filter(|it| matches!(it.shape, seized_geom::Shape::Line { .. }))
                .all(|it| it.format.color == 5)
        );
    }

    #[test]
    fn a_hidden_segment_layer_hides_linked_components_but_not_the_line() {
        // PRE-055 acceptance.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page(
                "1",
                seized_core::PageType::ProcessInstrumentation,
                "",
                "",
                "",
            )
            .unwrap();
        let mut coils = Vec::new();
        for y in [190.0, 150.0] {
            coils.push(
                s.place_symbol(
                    page,
                    seized_geom::Point::new(40.0, y),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap(),
            );
        }
        s.update_connections(true).unwrap();
        let area = s
            .create_segment(&NewSegment {
                parent: None,
                definition: Basic::StructureSegment.builtin_name(),
                designation: "A1".into(),
            })
            .unwrap();
        let po = s
            .create_segment(&NewSegment {
                parent: Some(area),
                definition: Basic::PlanningObject.builtin_name(),
                designation: "M1".into(),
            })
            .unwrap();
        let root = s.project.as_ref().unwrap().root;
        let doc = &s.session().unwrap().doc;
        let layers = seized_core::layers::Layers::of(doc);
        let general = layers.get(seized_core::layers::GRAPHICS).unwrap().clone();
        let (layer, mut ch) = seized_core::layers::create(&layers, root, &general);
        if let Some(Change::Insert(o)) = ch.first_mut() {
            o.props
                .insert_raw(seized_core::layers::VISIBLE_KEY, 0, Value::Bool(false));
        }
        ch.push(seized_core::planning::link(coils[0], po));
        // The layer is set at the superior: it reaches the planning object's functions.
        ch.push(Change::set(
            area,
            seized_core::segment_graphics::LAYER_COLOR_KEY,
            Value::Int(layer),
        ));
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("hide", ch)
            .unwrap();
        let content = s.page_content(page).unwrap();
        assert!(
            content.items.iter().all(|it| it.id != coils[0]),
            "the linked coil is hidden"
        );
        assert!(content.items.iter().any(|it| it.id == coils[1]));
        assert!(!content.connections.is_empty(), "the line stays");
    }

    #[test]
    fn a_cable_planning_object_is_drawn_between_two_boxes() {
        // PRE-009 through the app's polyline tool: from the source box to the target box.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::PrePlanning, "", "", "")
            .unwrap();
        let rect = |x: f64| seized_geom::Shape::Rectangle {
            corner: seized_geom::pt(x, 10.0),
            width: 40.0,
            height: 40.0,
            angle: 0.0,
        };
        for x in [10.0, 100.0] {
            s.insert_box(page, crate::tools::BoxKind::PrePlanningStructure, rect(x))
                .unwrap();
        }
        s.start_tool(crate::tools::Tool::ConnectionObjectLine {
            cable: true,
            points: Vec::new(),
        });
        assert!(
            s.connection_object_pick(page, seized_geom::pt(500.0, 500.0))
                .is_err()
        );
        for p in [(30.0, 30.0), (70.0, 30.0), (120.0, 30.0)] {
            s.connection_object_pick(page, seized_geom::pt(p.0, p.1))
                .unwrap();
        }
        let doc = &s.session().unwrap().doc;
        let cable = doc
            .of_class(sg::CLASS)
            .find(|o| sg::basic_of(doc, o) == Some(Basic::CablePlanningObject))
            .expect("the cable planning object");
        assert!(
            seized_core::segment_graphics::end_of(cable, seized_core::segment_graphics::TARGET_KEY)
                .is_some()
        );
        let id = cable.id;
        s.exchange_segment_ends(id).unwrap();
    }

    #[test]
    fn placing_connected_functions_puts_the_neighbours_beside() {
        // PRE-060 acceptance: the unplaced functions connected to a placed one are placed.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let root = s.project.as_ref().unwrap().root;
        let mut ids = Vec::new();
        for dt in ["K1", "K2"] {
            let doc = &s.session().unwrap().doc;
            let (f, ch) = seized_core::function::create(
                doc,
                root,
                COIL,
                &[(seized_core::identifier::Block::Device, dt.into())],
                &s.completion(),
            )
            .unwrap();
            s.project.as_mut().unwrap().session.commit("f", ch).unwrap();
            ids.push(f);
        }
        let (library, number) = s
            .symbol_for_definition(COIL)
            .expect("the project's libraries have a coil symbol");
        s.place_existing(
            page,
            ids[0],
            seized_geom::pt(40.0, 100.0),
            &library,
            number,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let options = s.session().unwrap().connections.clone();
        let o = seized_core::unplaced::new_object(
            doc,
            Some(seized_core::connection::End {
                function: ids[0],
                point: 1,
            }),
            Some(seized_core::connection::End {
                function: ids[1],
                point: 1,
            }),
            None,
            &options,
        )
        .unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("k", vec![seized_core::command::Change::Insert(o)])
            .unwrap();
        s.element_selection.ids = [ids[0]].into_iter().collect();
        assert_eq!(s.place_connected_functions().unwrap(), 1);
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(ids[1]).unwrap().parent, Some(page));
    }
}
