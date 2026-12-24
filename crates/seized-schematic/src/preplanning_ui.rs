//! Pre-planning in the application (T7.24, ADR-0113; spec PRE-005, PRE-009, PRE-022,
//! PRE-054, PRE-060): its commands, segment boxes and connection objects drawn on pages, and
//! the deletion of superfluous planning objects.

use eframe::egui;
use seized_core::command::Change;
use seized_core::object::ObjectId;
use seized_core::segment_graphics as graphics;
use seized_core::segments::{self as sg, Basic};

use crate::i18n::I18n;
use crate::state::AppState;

/// A segment just drawn on a page: a closed shape, or a connection planning object's line.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub page: ObjectId,
    pub shape: seized_geom::Shape,
    pub basic: Basic,
    /// Below this segment; none: below the box around it, or the page's segment.
    pub parent: Option<ObjectId>,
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
}

impl AppState {
    /// OK in the delete planning objects dialog (PRE-054).
    pub fn apply_planning_deletion(&mut self, rows: &[graphics::DeleteRow]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = graphics::delete_superfluous(doc, rows);
        self.preplanning_step("Delete planning objects", changes)
    }
}

/// The table the user adds [`FURTHER_COLUMNS`] to, by its remembered layout.
const DELETION_TABLE: &str = "planning_deletion";
/// The columns the delete planning objects dialog shows on demand (PRE-054).
const FURTHER_COLUMNS: [&str; 2] = ["Segment definition", "Description"];

/// Configure representation: the further columns shown (PRE-054).
fn deletion_columns(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let mut memory = state.table_memory(DELETION_TABLE);
    let before = memory.extra.clone();
    ui.menu_button(i.tr("Configure representation"), |ui| {
        for c in FURTHER_COLUMNS {
            let mut on = memory.extra.iter().any(|x| x == c);
            if ui.checkbox(&mut on, i.tr(c)).changed() {
                memory.extra.retain(|x| x != c);
                if on {
                    memory.extra.push(c.to_string());
                }
            }
        }
    });
    if memory.extra != before {
        state.set_table_memory(DELETION_TABLE, memory);
    }
}

fn deletion_table(state: &AppState, ui: &mut egui::Ui, i: &I18n, rows: &mut [graphics::DeleteRow]) {
    let extra = state.table_memory(DELETION_TABLE).extra;
    let shown = |c: &&str| extra.iter().any(|x| x == c);
    let titles = [
        "Designation",
        "Action",
        "Graphical pre-planning",
        "P&I diagram",
        "Detailed planning",
    ];
    egui::Grid::new(DELETION_TABLE)
        .striped(true)
        .show(ui, |ui| {
            for h in titles
                .iter()
                .chain(FURTHER_COLUMNS.iter().filter(|c| shown(c)))
            {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (k, r) in rows.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_space(16.0 * r.depth as f32);
                    ui.label(&r.designation);
                });
                let action = egui::ComboBox::from_id_salt((DELETION_TABLE, k))
                    .selected_text(i.tr(if r.delete { "Delete" } else { "None" }))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut r.delete, true, i.tr("Delete"));
                        ui.selectable_value(&mut r.delete, false, i.tr("None"));
                    })
                    .response;
                crate::widgets::name_control(
                    action,
                    &format!("{} {}", i.tr("Action"), r.designation),
                );
                for on in [r.pre_planning, r.pandi, r.detailed] {
                    ui.label(if on { "x" } else { "" });
                }
                for c in FURTHER_COLUMNS.iter().filter(|c| shown(c)) {
                    ui.label(if *c == FURTHER_COLUMNS[0] {
                        state.definition_title(&r.definition)
                    } else {
                        let text = r.description.get(&state.lang, &state.lang);
                        text.unwrap_or_default().to_string()
                    });
                }
                ui.end_row();
            }
        });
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
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| deletion_table(state, ui, &i, &mut rows));
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
                ui.separator();
                deletion_columns(state, ui, &i);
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

impl AppState {
    /// PRE-060: the unplaced functions connected to the selected placed function, placed
    /// with their definitions' first symbols so that autoconnect draws the wires between
    /// them; how many were placed.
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
        let neighbours = seized_core::unplaced::unplaced_neighbours(doc, f);
        self.one_step("Connected functions", |state| {
            let mut placed = 0;
            for id in neighbours {
                placed += usize::from(state.place_connected_function(page, f, id)?);
            }
            Ok(placed)
        })
    }

    /// Places function `id` beside `f`, with the wires between them; whether it could be.
    fn place_connected_function(
        &mut self,
        page: ObjectId,
        f: ObjectId,
        id: ObjectId,
    ) -> Result<bool, String> {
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
            return Ok(false);
        };
        let (library, number) =
            seized_core::component::symbol_for_page(doc, page, &library, number);
        let Some(place) = seized_core::component::symbol(doc, &library, number)
            .and_then(|s| seized_core::connected_placement::place(doc, page, f, id, &s))
        else {
            return Ok(false);
        };
        self.place_existing(page, id, place.at, &library, number, place.variant)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        for (connection, at) in seized_core::connected_placement::drawn(doc, page, id) {
            self.place_next_connection(page, at, 0.1, vec![connection])?;
        }
        Ok(true)
    }

    /// A click of the connection planning object tool (PRE-009): the first inside the
    /// source box, the next ones points, one inside another box the end.
    pub(crate) fn connection_object_pick(
        &mut self,
        page: ObjectId,
        p: seized_geom::Point,
    ) -> Result<(), String> {
        let crate::tools::Tool::ConnectionObjectLine {
            cable,
            points,
            existing,
        } = self.tools.active.clone()
        else {
            return Ok(());
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let at = |p| graphics::segment_at(doc, page, p);
        let inside = at(p);
        let start = points.first().and_then(|q| at(*q));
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
        let shape = seized_geom::Shape::Polyline {
            points,
            closed: false,
            bulges: Vec::new(),
        };
        if let Some(id) = existing {
            return self.place_existing_box(page, id, shape);
        }
        self.draw_segment(Drawn {
            page,
            shape,
            basic: if cable {
                Basic::CablePlanningObject
            } else {
                Basic::PipingPlanningObject
            },
            parent: None,
        })
    }

    /// The definitions a new segment drawn as `d` may have (PRE-009, PRE-022).
    fn drawn_definitions(&self, d: &Drawn) -> Result<Vec<String>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let names = sg::definitions(doc)
            .into_iter()
            .filter(|o| seized_core::segment_definition::Definition::of(o).basic() == d.basic)
            .map(|o| o.text(sg::NAME_KEY).to_string());
        if d.shape.is_closed() {
            let parent = match d.parent {
                Some(p) => p,
                None => graphics::parent_of(doc, d.page, &d.shape)?,
            };
            let v: Vec<String> = names
                .filter(|n| sg::insert_problem(doc, parent, n).is_none())
                .collect();
            if v.is_empty() {
                return Err("No segment of this kind can be inserted here".into());
            }
            return Ok(v);
        }
        let points = d.shape.vertices();
        let mut error = String::new();
        let v: Vec<String> = names
            .filter(
                |n| match graphics::new_line(doc, d.page, points.clone(), n, "") {
                    Ok(_) => true,
                    Err(e) => {
                        error = e;
                        false
                    }
                },
            )
            .collect();
        if v.is_empty() { Err(error) } else { Ok(v) }
    }

    /// A new segment drawn on a page: made at once when one definition fits, its properties
    /// opened; asked for otherwise (PRE-022).
    pub(crate) fn draw_segment(&mut self, d: Drawn) -> Result<(), String> {
        // PRE-054: a loop on a page without a structure segment is sorted into the structure
        // by hand.
        let mut d = d;
        if d.basic == Basic::PctLoop && self.drawn_definitions(&d).is_err() {
            let structures = self.structures_for(d.basic);
            let first = structures.first().ok_or(
                "The project has no structure segment a loop can go below. Create one first",
            )?;
            d.parent = Some(first.0);
            let definition = self.drawn_definitions(&d)?.remove(0);
            self.tools.cancel();
            self.drawn_segment = Some((d, definition));
            return Ok(());
        }
        let mut offered = self.drawn_definitions(&d)?;
        self.tools.cancel();
        if offered.len() == 1 {
            return self.insert_drawn(d, &offered.remove(0));
        }
        self.drawn_segment = Some((d, offered.remove(0)));
        Ok(())
    }

    /// Makes the segment drawn as `d` with definition `definition`.
    pub fn insert_drawn(&mut self, d: Drawn, definition: &str) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (label, (id, changes)) = if d.shape.is_closed() {
            let parent = match d.parent {
                Some(p) => p,
                None => graphics::parent_of(doc, d.page, &d.shape)?,
            };
            let designation =
                seized_core::segment_tree::proposed_designation(doc, parent, definition);
            let kind = match d.basic {
                Basic::StructureSegment => crate::tools::BoxKind::PrePlanningStructure,
                Basic::PctLoop => crate::tools::BoxKind::Loop,
                _ => crate::tools::BoxKind::PrePlanningObject,
            };
            let mut new =
                graphics::new_box_below(doc, parent, d.page, d.shape, definition, &designation)?;
            if d.basic == Basic::PctLoop {
                self.with_loop_symbol(new.0, &mut new.1);
            }
            (kind.insert_label(), new)
        } else {
            (
                "Insert connection planning object",
                graphics::new_line(doc, d.page, d.shape.vertices(), definition, "")?,
            )
        };
        let label = self.i18n.tr(label).to_string();
        self.commit_on_page(d.page, label, changes)?;
        if d.basic == Basic::PctLoop {
            self.keep_loop(id);
        }
        self.open_segment(id);
        Ok(())
    }

    /// PRE-009 Exchange source and target of connection planning object `id`.
    pub fn exchange_segment_ends(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = graphics::exchange(doc, id);
        self.preplanning_step("Exchange source and target", changes)
    }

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
        if self.start_loop_box(id) {
            return Ok(());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the segment no longer exists")?;
        if graphics::is_connection_object(doc, o) {
            let cable = sg::basic_of(doc, o) == Some(Basic::CablePlanningObject);
            self.start_tool(crate::tools::Tool::ConnectionObjectLine {
                cable,
                points: Vec::new(),
                existing: Some(id),
            });
            return Ok(());
        }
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

impl AppState {
    /// The user-defined properties the function lists of building automation read (PRE-036),
    /// as far as the project lacks them.
    fn add_function_list_properties(&mut self) -> Result<(), String> {
        let root = self.project_root()?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let changes = seized_core::building_automation::missing(&p.session.doc, root)?;
        let n = changes.len();
        if n > 0 {
            let label = self.i18n.tr("Function list properties").to_string();
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        self.status = format!("{} {n}", self.i18n.tr("Properties added:"));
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
            "data.function_list_properties",
            "Function list properties",
            "Add the properties of the VDI 3814 function list and of the BACnet object list to the segments of the project",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| s.add_function_list_properties().map_err(ActionError::Failed),
    );
    r.enabled_when("data.function_list_properties", AppState::can_edit);
    r.register(
        ActionDef::new(
            "edit.linked_segment",
            "Properties (pre-planning)",
            "Open the properties of the segment the selected component is linked to",
        ),
        |s: &mut AppState, _| {
            let id = s
                .selected_linked_segment()
                .ok_or_else(|| ActionError::Failed("Select a linked component".into()))?;
            s.open_segment(id);
            Ok(())
        },
    );
    r.enabled_when("edit.linked_segment", |s| {
        s.selected_linked_segment().is_some()
    });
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
                    existing: None,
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
    for (id, label, description, kind) in [
        (
            "insert.structure_segment_polygon",
            "Structure segment box (polygon)",
            "Draw a structure segment point by point on a pre-planning page; Space completes it",
            crate::tools::BoxKind::PrePlanningStructure,
        ),
        (
            "insert.planning_object_polygon",
            "Planning object box (polygon)",
            "Draw a planning object point by point on a pre-planning page; Space completes it",
            crate::tools::BoxKind::PrePlanningObject,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description).channels(crate::actions::NOT_ON_RIBBON),
            move |s: &mut AppState, _| {
                s.start_tool(crate::tools::Tool::Polyline {
                    points: Vec::new(),
                    closed: true,
                });
                s.tools.polygon_box = Some(kind);
                Ok(())
            },
        );
        r.enabled_when(id, AppState::can_edit);
    }
}

/// The question whether segments no page shows any more go too (PRE-022).
pub fn unplaced_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(ids) = state.unplaced_segments.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Delete segments"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(i.tr(
                "These segments are no longer placed on any page. Delete them from the pre-planning too?",
            ));
            if let Some(s) = state.session() {
                for o in ids.iter().filter_map(|id| s.doc.get(*id)) {
                    ui.label(sg::full_designation(&s.doc, o));
                }
            }
            ui.horizontal(|ui| {
                if ui.button(i.tr("Delete")).clicked() {
                    answer = Some(true);
                }
                if ui.button(i.tr("Keep")).clicked() {
                    answer = Some(false);
                }
            });
        });
    match answer {
        Some(true) => {
            if let Err(e) = state.delete_segments(&ids) {
                state.status = e;
            }
        }
        Some(false) => {}
        None => state.unplaced_segments = Some(ids),
    }
}

/// The question for the definition of a segment just drawn, when several fit (PRE-022).
pub fn drawn_segment_window(state: &mut AppState, ctx: &egui::Context) {
    let Some((mut d, mut definition)) = state.drawn_segment.take() else {
        return;
    };
    let i = state.i18n.clone();
    let structures = d.parent.map(|_| state.structures_for(d.basic));
    let offered = state.drawn_definitions(&d).unwrap_or_default();
    if !offered.contains(&definition)
        && let Some(first) = offered.first()
    {
        definition = first.clone();
    }
    let mut answer = None;
    egui::Window::new(i.tr("Select a segment definition"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            // PRE-054: where a loop goes in the structure.
            if let Some(list) = &structures {
                let l = ui.label(i.tr("Structure segment"));
                let name = |id| {
                    let found = list.iter().find(|(x, _)| Some(*x) == id);
                    found.map_or("", |(_, n)| n.as_str())
                };
                egui::ComboBox::from_id_salt("drawn_structure")
                    .selected_text(name(d.parent))
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        for (id, n) in list {
                            ui.selectable_value(&mut d.parent, Some(*id), n);
                        }
                    })
                    .response
                    .labelled_by(l.id);
            }
            crate::segment_nav_ui::definition_choice(state, ui, &i, &offered, &mut definition);
            ui.horizontal(|ui| {
                if ui.button(i.tr("OK")).clicked() {
                    answer = Some(true);
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
    match answer {
        Some(true) => {
            if let Err(e) = state.insert_drawn(d, &definition) {
                state.status = e;
            }
        }
        Some(false) => {}
        None => state.drawn_segment = Some((d, definition)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::segment_nav_ui::NewSegment;
    use crate::state::Dialog;
    use seized_core::format::Choice;
    use seized_core::identifier::Block;
    use seized_core::value::Value;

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
            d.set_text(seized_core::pct::MEASURAND_KEY, "T");
            d.set_text(seized_core::pct::PROCESSING_KEY, "I, C");
            d.compose();
            s.apply_segment(&mut d).unwrap();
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
            d.set_text(sg::component_key(Block::FunctionDesignation), v);
            s.apply_segment(&mut d).unwrap();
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
            d.set_text(sg::component_key(Block::Device), "M");
            d.new_counter();
            s.apply_segment(&mut d).unwrap();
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
        assert_eq!(graphics::placements_of(doc, id).len(), 2);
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
        s.place_preplanned(&[seized_core::planning_place::Item::segment(l)], None)
            .unwrap();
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
                vec![Change::set(l, graphics::COLOR_KEY, Value::Int(5))],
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
            graphics::LAYER_COLOR_KEY,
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
            existing: None,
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
        assert!(graphics::end_of(cable, graphics::TARGET_KEY).is_some());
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
        // The wire between them is drawn: the connection is no longer an unplaced one.
        let between: Vec<_> = seized_core::connection::connections(doc)
            .filter(|k| {
                let ends = [k.source(), k.target()].map(|e| e.map(|e| (e.function, e.point)));
                ends.contains(&Some((ids[0], 1))) && ends.contains(&Some((ids[1], 1)))
            })
            .collect();
        assert_eq!(between.len(), 1);
        assert!(!seized_core::unplaced::is_unplaced(between[0].0));
        // All of it is one step.
        s.undo(1).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_ne!(doc.get(ids[1]).unwrap().parent, Some(page));
    }
}
