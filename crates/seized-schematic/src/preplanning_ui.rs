//! Pre-planning in the application (T7.24, ADR-0113; spec PRE-001…006): the pre-planning
//! navigator with its segment tree, the segment properties (structure identifiers with
//! their complete values, the product aspect counter) and the Configure segment
//! definitions dialog.

use eframe::egui;
use seized_core::command::Change;
use seized_core::format::Choice;
use seized_core::identifier::{Block, DEVICE_BLOCKS};
use seized_core::object::ObjectId;
use seized_core::segments::{self as sg, Basic, Definition};
use seized_core::value::{MlText, Value};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PreplanningNav {
    pub selected: Option<ObjectId>,
    /// "New segment" asked: the definitions offered below the selection.
    pub new_segment: Option<NewSegment>,
    /// The list view instead of the tree (PRE-011).
    pub list: bool,
    /// The segment copied, for Insert link (PRE-018).
    pub copied: Option<ObjectId>,
    /// New device (planning object) asked below the segment: the part number typed
    /// (PRE-017).
    pub new_device: Option<(ObjectId, String)>,
    /// Create (false) or insert (true) a pre-planning macro at the segment: the file and
    /// description typed (PRE-019).
    pub macro_file: Option<(ObjectId, bool, String, String)>,
}

/// New structure segment / planning object (PRE-002, PRE-003): its definition and
/// designation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewSegment {
    pub parent: Option<ObjectId>,
    pub definition: String,
    pub designation: String,
}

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

/// The Configure segment definitions dialog (PRE-006).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DefinitionsDialog {
    pub selected: Option<ObjectId>,
    pub edit: Option<Definition>,
    /// New definition: its name and basic kind.
    pub new_name: String,
    pub new_basic: i64,
    pub only_deprecated: bool,
    pub file: String,
    pub error: Option<String>,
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

    /// The definitions a new segment below `parent` may have (PRE-005).
    pub fn definitions_below(&self, parent: ObjectId) -> Vec<String> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        sg::definitions(&s.doc)
            .into_iter()
            .map(|d| d.text(sg::NAME_KEY).to_string())
            .filter(|n| sg::insert_problem(&s.doc, parent, n).is_none())
            .collect()
    }

    /// New segment (PRE-002, PRE-003): of `d.definition` below `d.parent` (the project when
    /// none).
    pub fn create_segment(&mut self, d: &NewSegment) -> Result<ObjectId, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let parent = d.parent.unwrap_or(p.root);
        let (id, change) =
            sg::new_segment(&p.session.doc, parent, &d.definition, d.designation.trim())?;
        self.preplanning_step("New segment", vec![change])?;
        self.preplanning_nav.selected = Some(id);
        Ok(id)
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
                text(sg::DESIGNATION_KEY, &pct::compose(&probe));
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

    /// Opens Configure segment definitions (PRE-006; not in multi-user operation).
    pub fn open_segment_definitions(&mut self) -> Result<(), String> {
        // PRE-006: not in multi-user operation: the project-wide lock, or a refusal.
        self.lock_project()?;
        self.dialog = Some(Dialog::SegmentDefinitions(DefinitionsDialog::default()));
        Ok(())
    }

    /// Creates the user definition named `name` of basic kind `basic` (PRE-006), the
    /// built-in definition's settings as its start.
    pub fn new_segment_definition(&mut self, name: &str, basic: Basic) -> Result<ObjectId, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        // A user definition starts from its kind's built-in settings: it goes where they go.
        let mut d = Definition::builtin(basic);
        d.name = name.trim().to_string();
        d.displayed = d.name.clone();
        let (id, change) = sg::create_definition(&p.session.doc, p.root, &d, &self.lang)?;
        let changes = vec![change];
        self.preplanning_step("New segment definition", changes)?;
        Ok(id)
    }
}

impl AppState {
    /// Whether segment `o` passes the navigator's filter (PRE-011).
    pub fn segment_passes(&self, o: &seized_core::object::Object) -> bool {
        self.nav_passes(crate::filter_ui::NavList::Segments, o)
    }

    /// Delete (PRE-012): `ids` with their sub-branches; links to deleted segments go too.
    pub fn delete_segments(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = sg::delete(doc, ids);
        self.preplanning_step("Delete segments", changes)?;
        self.preplanning_nav.selected = None;
        Ok(())
    }

    /// Number PCT loops (PRE-040): the loops and loop functions of segments `ids` and their
    /// branches, loops first so their functions can take the new numbers; how many changed.
    pub fn number_pct_loops(&mut self, ids: &[ObjectId]) -> Result<usize, String> {
        use seized_core::pct;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let n = pct::Numbering::from_settings(&self.settings);
        let changes = pct::number_branch(doc, ids, &n);
        let count = changes
            .iter()
            .filter(|c| matches!(c, Change::SetProp { key, .. } if key == pct::NUMBER_KEY))
            .count();
        self.preplanning_step("Number PCT loops", changes)?;
        Ok(count)
    }

    /// Duplicate (PRE-012): the segment with its sub-structure, numbers incremented.
    pub fn duplicate_segment(&mut self, id: ObjectId) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (copy, changes) = sg::duplicate(doc, id)?;
        self.preplanning_step("Duplicate segment", changes)?;
        self.preplanning_nav.selected = Some(copy);
        Ok(copy)
    }

    /// Insert link (PRE-018): the copied segment linked below `parent`.
    pub fn insert_segment_link(&mut self, parent: ObjectId) -> Result<ObjectId, String> {
        let target = self
            .preplanning_nav
            .copied
            .ok_or("Copy the segment to link first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, change) = sg::new_link(doc, parent, target)?;
        self.preplanning_step("Insert link", vec![change])?;
        Ok(id)
    }

    /// A list cell typed in place (PRE-011): the designation or description of segment
    /// `id`.
    pub fn set_segment_cell(&mut self, id: ObjectId, key: &str, text: &str) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("No such segment")?;
        let value = if key == sg::DESCRIPTION_KEY {
            let mut m = match o.get(key) {
                Some(Value::MlText(m)) => m.clone(),
                _ => MlText::new(),
            };
            m.set(self.lang.clone(), text.trim());
            Value::MlText(m)
        } else {
            Value::Text(text.trim().to_string())
        };
        if o.get(key) == Some(&value) {
            return Ok(());
        }
        self.preplanning_step("Segment properties", vec![Change::set(id, key, value)])
    }
}

enum Ask {
    New(ObjectId),
    NewDevice(ObjectId),
    Place(ObjectId),
    Generate(ObjectId),
    Assign(ObjectId),
    Split,
    MacroFile(ObjectId, bool),
    Copy(ObjectId),
    Link(ObjectId),
    Duplicate(ObjectId),
    /// PRE-009: exchange source and target of a connection planning object.
    Exchange(ObjectId),
    /// PRE-024: the Update detailed planning dialog for this segment.
    UpdateDetailed(ObjectId),
    /// PRE-037: the import dialog below this segment.
    Import(ObjectId),
    /// PRE-030: the segment's template assignment removed, reset; a template made of it.
    RemoveTemplate(ObjectId),
    ResetTemplate(ObjectId),
    NewTemplate(ObjectId),
    /// PRE-033: the protection dialog on the segment.
    Protection(ObjectId),
    /// PRE-040: number the PCT loops and loop functions of the segment's branch.
    NumberLoops(ObjectId),
    Delete(ObjectId),
    Properties(ObjectId),
    GoTo(ObjectId),
}

fn menu(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    id: ObjectId,
    link: bool,
    ask: &mut Option<Ask>,
) {
    let edit = state.can_edit();
    let mut item = |ui: &mut egui::Ui, enabled: bool, label: &str, a: Ask| {
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr(label)))
            .clicked()
        {
            *ask = Some(a);
            ui.close();
        }
    };
    if link {
        item(ui, true, "Go to (cross-referenced)", Ask::GoTo(id));
        item(ui, edit, "Delete", Ask::Delete(id));
        return;
    }
    item(ui, edit, "New segment…", Ask::New(id));
    item(
        ui,
        edit,
        "New device (planning object)…",
        Ask::NewDevice(id),
    );
    item(ui, true, "Copy", Ask::Copy(id));
    item(
        ui,
        edit && state.preplanning_nav.copied.is_some(),
        "Insert link",
        Ask::Link(id),
    );
    item(ui, edit, "Duplicate", Ask::Duplicate(id));
    item(ui, edit, "Number PCT loops", Ask::NumberLoops(id));
    let connection_object = state
        .session()
        .and_then(|s| {
            s.doc
                .get(id)
                .map(|o| seized_core::segment_graphics::is_connection_object(&s.doc, o))
        })
        .unwrap_or(false);
    item(
        ui,
        edit && connection_object,
        "Exchange source and target",
        Ask::Exchange(id),
    );
    item(ui, edit, "Delete", Ask::Delete(id));
    item(ui, true, "Properties", Ask::Properties(id));
    item(ui, edit, "Protection…", Ask::Protection(id));
    ui.separator();
    // PRE-030.
    let templated = state
        .session()
        .and_then(|s| s.doc.get(id))
        .is_some_and(|o| {
            !o.text(seized_core::segment_template::SEGMENT_KEY)
                .is_empty()
        });
    item(
        ui,
        edit,
        "New segment template from segment",
        Ask::NewTemplate(id),
    );
    item(
        ui,
        edit && templated,
        "Reset to segment template",
        Ask::ResetTemplate(id),
    );
    item(
        ui,
        edit && templated,
        "Remove segment template",
        Ask::RemoveTemplate(id),
    );
    ui.separator();
    // PRE-020, PRE-021, PRE-025: detailed planning.
    item(
        ui,
        edit && state.selected_page.is_some(),
        "Place",
        Ask::Place(id),
    );
    item(ui, edit, "Generate new page from macro", Ask::Generate(id));
    // PRE-024, PRE-037.
    item(
        ui,
        edit,
        "Update detailed planning…",
        Ask::UpdateDetailed(id),
    );
    item(ui, edit, "Import pre-planning data…", Ask::Import(id));
    item(ui, edit, "Assign", Ask::Assign(id));
    item(ui, edit, "Split", Ask::Split);
    // PRE-019.
    item(
        ui,
        true,
        "Create pre-planning macro…",
        Ask::MacroFile(id, false),
    );
    item(
        ui,
        edit,
        "Insert pre-planning macro…",
        Ask::MacroFile(id, true),
    );
}

fn run(state: &mut AppState, root: ObjectId, a: Ask) {
    let r = match a {
        Ask::New(parent) => {
            let definition = state
                .definitions_below(parent)
                .into_iter()
                .next()
                .unwrap_or_default();
            state.preplanning_nav.new_segment = Some(NewSegment {
                parent: Some(parent),
                definition,
                designation: String::new(),
            });
            Ok(())
        }
        Ask::Place(id) => match state.selected_page {
            // PRE-022: on a pre-planning page the segment is placed as a box.
            // PRE-046: a piping planning object goes onto a line of a P&I page.
            Some(page)
                if state.is_pid_page(page)
                    && state
                        .session()
                        .and_then(|s| s.doc.get(id))
                        .is_some_and(|o| {
                            sg::basic_of(&state.session().expect("checked").doc, o)
                                == Some(Basic::PipingPlanningObject)
                        }) =>
            {
                state.start_tool(crate::tools::Tool::PlacePipingPoint { object: Some(id) });
                Ok(())
            }
            // PRE-044, PRE-045: on a P&I page too (loops as instruments, segments as boxes).
            Some(page) if state.is_segment_page(page) => state.start_segment_box(id),
            Some(page) => state.place_planning_object(page, id).map(|_| ()),
            None => Err("Open the page to place on".into()),
        },
        Ask::Generate(id) => state.generate_pages_from_macros(&[id]).map(|_| ()),
        Ask::Assign(id) => state.assign_segment_to_selection(id),
        Ask::Split => state.split_selection(),
        Ask::MacroFile(id, insert) => {
            state.preplanning_nav.macro_file = Some((id, insert, String::new(), String::new()));
            Ok(())
        }
        Ask::NewDevice(parent) => {
            state.preplanning_nav.new_device = Some((parent, String::new()));
            Ok(())
        }
        Ask::Copy(id) => {
            state.preplanning_nav.copied = Some(id);
            Ok(())
        }
        Ask::Link(parent) => state.insert_segment_link(parent).map(|_| ()),
        Ask::Duplicate(id) => state.duplicate_segment(id).map(|_| ()),
        Ask::Exchange(id) => state.exchange_segment_ends(id),
        Ask::UpdateDetailed(id) => {
            state.planning_update = Some((vec![id], Default::default()));
            Ok(())
        }
        Ask::Import(id) => {
            state.open_import(id);
            Ok(())
        }
        Ask::RemoveTemplate(id) => state.unassign_template(id),
        Ask::ResetTemplate(id) => state.reset_to_template(id),
        Ask::NewTemplate(id) => state.template_from_segment(id).map(|_| ()),
        Ask::Protection(id) => state.open_protection(vec![id]),
        Ask::NumberLoops(id) => state.number_pct_loops(&[id]).map(|_| ()),
        Ask::Delete(id) => state.delete_segments(&[id]),
        Ask::Properties(id) => {
            state.open_segment(id);
            Ok(())
        }
        Ask::GoTo(link) => {
            let target = state
                .session()
                .and_then(|s| s.doc.get(link))
                .and_then(sg::link_target);
            state.preplanning_nav.selected = target.or(Some(root));
            Ok(())
        }
    };
    if let Err(e) = r {
        state.status = e;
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

/// The pre-planning navigator (PRE-011): tree or list, filtered.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let Some(root) = state.project.as_ref().map(|p| p.root) else {
        ui.weak(i.tr("No project is open."));
        return;
    };
    ui.horizontal(|ui| {
        ui.selectable_value(&mut state.preplanning_nav.list, false, i.tr("Tree"));
        ui.selectable_value(&mut state.preplanning_nav.list, true, i.tr("List"));
        let parent = state.preplanning_nav.selected.unwrap_or(root);
        if ui
            .add_enabled(state.can_edit(), egui::Button::new(i.tr("New segment…")))
            .clicked()
        {
            run(state, root, Ask::New(parent));
        }
        if ui.button(i.tr("Segment definitions…")).clicked()
            && let Err(e) = state.open_segment_definitions()
        {
            state.status = e;
        }
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Segments);
    if let Some(mut n) = state.preplanning_nav.new_segment.clone() {
        let offered = state.definitions_below(n.parent.unwrap_or(root));
        let mut done = false;
        egui::ComboBox::from_label(i.tr("Segment definition"))
            .selected_text(n.definition.clone())
            .show_ui(ui, |ui| {
                for d in &offered {
                    ui.selectable_value(&mut n.definition, d.clone(), d);
                }
            });
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Designation"));
            ui.text_edit_singleline(&mut n.designation)
                .labelled_by(l.id);
            if ui.button(i.tr("OK")).clicked() {
                match state.create_segment(&n) {
                    Ok(_) => done = true,
                    Err(e) => state.status = e,
                }
            }
            if ui.button(i.tr("Cancel")).clicked() {
                done = true;
            }
        });
        state.preplanning_nav.new_segment = (!done).then_some(n);
    }
    if let Some((parent, mut number)) = state.preplanning_nav.new_device.clone() {
        let mut done = false;
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Part number"));
            ui.text_edit_singleline(&mut number).labelled_by(l.id);
            if ui.button(i.tr("OK")).clicked() {
                match state.new_device_planning_object(parent, number.trim(), "") {
                    Ok(_) => done = true,
                    Err(e) => state.status = e,
                }
            }
            if ui.button(i.tr("Cancel")).clicked() {
                done = true;
            }
        });
        state.preplanning_nav.new_device = (!done).then_some((parent, number));
    }
    if let Some((seg, insert, mut file, mut description)) = state.preplanning_nav.macro_file.clone()
    {
        let mut done = false;
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("File"));
            ui.text_edit_singleline(&mut file).labelled_by(l.id);
            if !insert {
                let l = ui.label(i.tr("Description"));
                ui.text_edit_singleline(&mut description).labelled_by(l.id);
            }
            if ui.button(i.tr("OK")).clicked() {
                let path = std::path::PathBuf::from(file.trim());
                let r = if insert {
                    state.insert_preplanning_macro(seg, &path)
                } else {
                    match state.save_preplanning_macro(seg, &path, &description, false) {
                        Ok(()) => Ok(()),
                        // Never overwritten unasked.
                        Err(seized_store::preplanning_macro::SaveError::Exists) => {
                            Err("The file exists: choose another name".to_string())
                        }
                        Err(seized_store::preplanning_macro::SaveError::Failed(e)) => Err(e),
                    }
                };
                match r {
                    Ok(()) => done = true,
                    Err(e) => state.status = e,
                }
            }
            if ui.button(i.tr("Cancel")).clicked() {
                done = true;
            }
        });
        state.preplanning_nav.macro_file = (!done).then_some((seg, insert, file, description));
    }
    ui.separator();
    let Some(s) = state.session() else { return };
    let doc = s.doc.clone();
    let pass = |o: &seized_core::object::Object| state.segment_passes(o);
    let mut dropped: Option<(ObjectId, String, String)> = None;
    let mut ask = None;
    let mut pick = None;
    let mut edits: Vec<(ObjectId, &'static str, String)> = Vec::new();
    let syntax = state.completion().syntax.clone();
    let lang = state.lang.clone();
    egui::ScrollArea::both().show(ui, |ui| {
        if !state.preplanning_nav.list {
            for (id, depth) in sg::tree_rows(&doc, root, &pass) {
                let Some(o) = doc.get(id) else { continue };
                let link = sg::is_link(o);
                let label = if link {
                    let t = sg::link_target(o).and_then(|t| doc.get(t));
                    format!(
                        "-> {}",
                        t.map_or_else(String::new, |t| sg::full_designation(&doc, t))
                    )
                } else {
                    let kind = sg::basic_of(&doc, o).map_or("", |b| b.name());
                    format!("{} ({})", o.text(sg::DESIGNATION_KEY), i.tr(kind))
                };
                ui.horizontal(|ui| {
                    ui.add_space(depth as f32 * 14.0);
                    let r = ui.selectable_label(state.preplanning_nav.selected == Some(id), label);
                    if r.clicked() {
                        pick = Some(id);
                    }
                    if r.double_clicked() {
                        ask = Some(if link {
                            Ask::GoTo(id)
                        } else {
                            Ask::Properties(id)
                        });
                    }
                    r.context_menu(|ui| menu(ui, &i, state, id, link, &mut ask));
                    // PRE-017: a part dropped on a segment makes a planning object below it.
                    if let Some(part) =
                        r.dnd_release_payload::<crate::device_insert_ui::DraggedPart>()
                    {
                        dropped = Some((id, part.0.clone(), part.1.clone()));
                    }
                });
            }
            return;
        }
        // The list (PRE-011): definition, designation, description and two identifiers,
        // the designation and description typed in place.
        let columns = [
            "Segment definition",
            "Designation",
            "Description",
            "Function designation",
            "Location designation",
        ];
        egui::Grid::new("preplanning_list")
            .striped(true)
            .num_columns(5)
            .show(ui, |ui| {
                for c in columns {
                    ui.strong(i.tr(c));
                }
                ui.end_row();
                for id in sg::list_rows(&doc, &pass) {
                    let Some(o) = doc.get(id) else { continue };
                    let r = ui.selectable_label(
                        state.preplanning_nav.selected == Some(id),
                        o.text(sg::DEFINITION_KEY),
                    );
                    if r.clicked() {
                        pick = Some(id);
                    }
                    r.context_menu(|ui| menu(ui, &i, state, id, false, &mut ask));
                    for key in [sg::DESIGNATION_KEY, sg::DESCRIPTION_KEY] {
                        let mut text = match o.get(key) {
                            Some(Value::MlText(m)) => m.get(&lang, &lang).unwrap_or("").to_string(),
                            _ => o.text(key).to_string(),
                        };
                        let before = text.clone();
                        let e = ui.text_edit_singleline(&mut text);
                        if e.lost_focus() && text != before {
                            edits.push((id, key, text));
                        }
                    }
                    for b in [Block::FunctionDesignation, Block::LocationDesignation] {
                        ui.label(sg::complete(&doc, o, b, &syntax));
                    }
                    ui.end_row();
                }
            });
    });
    if let Some(id) = pick {
        state.preplanning_nav.selected = Some(id);
    }
    if let Some((parent, number, variant)) = dropped
        && let Err(e) = state.new_device_planning_object(parent, &number, &variant)
    {
        state.status = e;
    }
    for (id, key, text) in edits {
        if let Err(e) = state.set_segment_cell(id, key, &text) {
            state.status = e;
        }
    }
    if let Some(a) = ask {
        run(state, root, a);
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

/// Configure segment definitions; true when it closes.
pub fn definitions_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DefinitionsDialog,
) -> bool {
    let Some(s) = state.session() else {
        return true;
    };
    let lang = state.lang.clone();
    let defs: Vec<(ObjectId, Definition)> = sg::definitions(&s.doc)
        .into_iter()
        .map(|o| (o.id, Definition::of(o, &lang)))
        .filter(|(_, x)| !d.only_deprecated || x.do_not_use)
        .collect();
    ui.checkbox(
        &mut d.only_deprecated,
        i.tr("Only display \"do not use anymore\""),
    );
    ui.horizontal(|ui| {
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                for basic in Basic::ALL {
                    ui.strong(i.tr(basic.name()));
                    for (id, x) in defs.iter().filter(|(_, x)| x.basic() == *basic) {
                        if ui
                            .selectable_label(d.selected == Some(*id), format!("  {}", x.name))
                            .clicked()
                        {
                            d.selected = Some(*id);
                            d.edit = Some(x.clone());
                        }
                    }
                }
            });
        if let Some(e) = d.edit.as_mut() {
            ui.vertical(|ui| {
                ui.label(format!("{}: {}", i.tr("Identifying name"), e.name));
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Displayed name"));
                    ui.text_edit_singleline(&mut e.displayed).labelled_by(l.id);
                });
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Preceding sign"));
                    ui.text_edit_singleline(&mut e.sign).labelled_by(l.id);
                });
                ui.checkbox(
                    &mut e.sign_at_start,
                    i.tr("Preceding sign also at the beginning"),
                );
                ui.checkbox(&mut e.do_not_use, i.tr("Do not use anymore"));
                ui.label(i.tr("Can be inserted in"));
                for (_, other) in &defs {
                    let mut on = e.insert_in.contains(&other.name);
                    if ui.checkbox(&mut on, &other.name).changed() {
                        if on {
                            e.insert_in.push(other.name.clone());
                        } else {
                            e.insert_in.retain(|n| *n != other.name);
                        }
                    }
                }
            });
        }
    });
    ui.separator();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("New definition"));
        ui.text_edit_singleline(&mut d.new_name).labelled_by(l.id);
        egui::ComboBox::from_id_salt("segdef_basic")
            .selected_text(i.tr(Basic::from_code(d.new_basic).name()))
            .show_ui(ui, |ui| {
                for b in Basic::ALL {
                    ui.selectable_value(&mut d.new_basic, b.code(), i.tr(b.name()));
                }
            });
        if ui.button(i.tr("New")).clicked() {
            match state.new_segment_definition(&d.new_name, Basic::from_code(d.new_basic)) {
                Ok(id) => {
                    d.selected = Some(id);
                    d.new_name.clear();
                    d.error = None;
                }
                Err(e) => d.error = Some(e),
            }
        }
        if ui
            .add_enabled(d.selected.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(id) = d.selected
        {
            let r = state
                .session()
                .ok_or_else(|| "no project is open".to_string())
                .and_then(|s| sg::delete_definition(&s.doc, id))
                .and_then(|c| state.preplanning_step("Delete segment definition", c));
            match r {
                Ok(()) => {
                    d.selected = None;
                    d.edit = None;
                }
                Err(e) => d.error = Some(e),
            }
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("File"));
        ui.text_edit_singleline(&mut d.file).labelled_by(l.id);
        if ui
            .add_enabled(d.selected.is_some(), egui::Button::new(i.tr("Export")))
            .clicked()
            && let Some(id) = d.selected
            && let Err(e) = state.export_segment_definitions(&[id], &d.file)
        {
            d.error = Some(e);
        }
        if ui.button(i.tr("Import")).clicked()
            && let Err(e) = state.import_segment_definitions(&d.file)
        {
            d.error = Some(e);
        }
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    let mut done = false;
    ui.horizontal(|ui| {
        let apply = ui.button(i.tr("Apply")).clicked();
        let ok = ui.button(i.tr("OK")).clicked();
        if (apply || ok)
            && let (Some(id), Some(e)) = (d.selected, d.edit.clone())
        {
            let r = state
                .session()
                .map(|s| sg::set_definition(&s.doc, id, &e, &lang))
                .unwrap_or_default();
            d.error = state.preplanning_step("Segment definition", r).err();
        }
        done = ok && d.error.is_none();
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

    /// Exports definitions `ids` to `file` (PRE-006).
    pub fn export_segment_definitions(
        &mut self,
        ids: &[ObjectId],
        file: &str,
    ) -> Result<(), String> {
        if file.trim().is_empty() {
            return Err("Enter the file".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let text = sg::export(doc, ids, &self.lang);
        std::fs::write(file.trim(), text).map_err(|e| e.to_string())
    }

    /// Imports the definitions of `file` the project lacks (PRE-006).
    pub fn import_segment_definitions(&mut self, file: &str) -> Result<(), String> {
        let text = std::fs::read_to_string(file.trim()).map_err(|e| e.to_string())?;
        let p = self.project.as_ref().ok_or("no project is open")?;
        let changes = sg::import(&p.session.doc, p.root, &text, &self.lang)?;
        self.preplanning_step("Import segment definitions", changes)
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
        // PRE-006.
        s.new_segment_definition("ACME.Pump.Type1", Basic::PlanningObject)
            .unwrap();
        assert!(
            s.new_segment_definition("Pump", Basic::PlanningObject)
                .is_err()
        );
        assert!(
            s.new_segment_definition("SeizedSoftware.Pump", Basic::PlanningObject)
                .is_err()
        );
        let file = tmp.path().join("defs.json");
        let id = sg::definition(&s.session().unwrap().doc, "ACME.Pump.Type1")
            .unwrap()
            .id;
        s.export_segment_definitions(&[id], file.to_str().unwrap())
            .unwrap();
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("ACME.Pump.Type1")
        );
    }

    #[test]
    fn navigator_commands_duplicate_link_and_edit_in_place() {
        // PRE-012: duplicating "M1" gives "M2"; PRE-018: a link deleted keeps its target,
        // the target deleted takes its links; PRE-011: a list cell typed in place.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let structure = Basic::StructureSegment.builtin_name();
        let new = |s: &mut AppState, parent: Option<ObjectId>, def: &str, d: &str| {
            s.create_segment(&NewSegment {
                parent,
                definition: def.into(),
                designation: d.into(),
            })
            .unwrap()
        };
        let a = new(&mut s, None, &structure, "A1");
        let m = new(&mut s, Some(a), &Basic::PlanningObject.builtin_name(), "M1");
        let copy = s.duplicate_segment(a).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(copy).unwrap().text(sg::DESIGNATION_KEY), "A2");
        assert_eq!(sg::children(doc, copy)[0].text(sg::DESIGNATION_KEY), "M2");
        // Links.
        s.preplanning_nav.copied = Some(m);
        let link = s.insert_segment_link(copy).unwrap();
        s.delete_segments(&[link]).unwrap();
        assert!(s.session().unwrap().doc.get(m).is_some());
        let link = s.insert_segment_link(copy).unwrap();
        s.delete_segments(&[a]).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(doc.get(link).is_none() && doc.get(m).is_none());
        // In place.
        s.set_segment_cell(copy, sg::DESCRIPTION_KEY, "Line 2")
            .unwrap();
        s.set_segment_cell(copy, sg::DESIGNATION_KEY, "B").unwrap();
        let o = s.session().unwrap().doc.get(copy).unwrap().clone();
        assert_eq!(o.text(sg::DESIGNATION_KEY), "B");
        assert!(matches!(o.get(sg::DESCRIPTION_KEY), Some(Value::MlText(_))));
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
        use seized_core::format::Choice;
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
        run(&mut s, area, Ask::Place(l));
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
