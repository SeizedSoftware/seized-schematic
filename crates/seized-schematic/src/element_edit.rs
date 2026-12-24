//! Editing the selected elements (T2.12; spec GED-024, GED-029, GED-014 for graphics): delete,
//! move, rotate, mirror, scale, stretch, duplicate, and the element clipboard.
//!
//! Every edit is one undoable step that also records who changed the page last (PAGE-004).
//! Copies are new objects that keep every property of their original but their full DT:
//! copied components keep their displayed DT, completed where they land (ADR-0022). The
//! copies become the selection, so they can be moved on at once.

use eframe::egui;
use seized_core::command::{Change, Edit};
use seized_core::graphics;
use seized_core::object::{Object, ObjectId};
use seized_core::value::Value;
use seized_geom::{Point, Rect, Shape, Transform};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use crate::tools::{Align, Tool};

/// Copies an edit inserts (ADR-0022): their components' DTs as noted where they were copied
/// from, by the copies' ids, and the managed auxiliary functions following each main one.
#[derive(Debug, Clone, Default)]
pub(crate) struct Copied {
    pub note: seized_core::adoption::Snapshot,
    pub follow: Vec<(ObjectId, Vec<ObjectId>)>,
    /// Every copy: its functions' devices are numbered as the insertion mode says (NUM-027).
    pub functions: Vec<ObjectId>,
    /// Each copied object's copy, by the original's id.
    pub map: std::collections::HashMap<ObjectId, ObjectId>,
    /// RPT-017: the embedded reports that went along, as their new blocks, and the names
    /// the copied functions' devices had (by the copy), to rename what the reports select.
    pub reports: Vec<ObjectId>,
    pub device_names: Vec<(ObjectId, Vec<String>)>,
    /// PRE-054, PRE-056: for each time segments went along, what was copied and its copies.
    pub structures: Vec<Structure>,
}

/// Segments going along with copies, to be sorted into the project's structure.
#[derive(Debug, Clone, Default)]
pub(crate) struct Structure {
    pub objects: Vec<Object>,
    pub copies: std::collections::HashSet<ObjectId>,
}

/// Where the segments of a paste go (PRE-054).
#[derive(Debug, Clone, PartialEq)]
pub enum Sorting {
    /// As [`seized_core::segment_carry::propose`] says, without asking.
    Proposed,
    Chosen {
        to: std::collections::BTreeMap<ObjectId, seized_core::segment_tree::Destination>,
        number: bool,
    },
}

impl Copied {
    fn extend(&mut self, other: Copied) {
        self.note.extend(other.note);
        self.follow.extend(other.follow);
        self.functions.extend(other.functions);
        self.map.extend(other.map);
        self.reports.extend(other.reports);
        self.device_names.extend(other.device_names);
        self.structures.extend(other.structures);
    }
}

/// What an answered insertion mode dialog goes on to make (NUM-027, NUM-028).
#[derive(Debug, Clone, PartialEq)]
pub enum Copying {
    /// The clipboard or the macro at the cursor, moved by `offset`.
    Paste { page: ObjectId, offset: Point },
    /// The selection, `total` in all, each `offset` from the one before (GED-024).
    Duplicate {
        page: ObjectId,
        offset: Point,
        total: u32,
    },
    /// One copy of the selection, moved, turned or mirrored by `by`.
    Transformed { page: ObjectId, by: Transform },
    /// Items of a layout space (P3D-022).
    Items(crate::edit3d_ui::Items3d),
    /// The layout spaces on the clipboard (P3D-007).
    LayoutSpaces(crate::layout_copy_ui::PasteLayouts),
    /// The 3D macro in hand, at `frame` of mounting surface `surface` (P3D-044).
    Macro3d {
        surface: ObjectId,
        frame: seized_geom::model3d::Rigid,
    },
}

impl Copying {
    /// The page copied on; none in 3D.
    pub(crate) fn page(&self) -> Option<ObjectId> {
        match self {
            Copying::Paste { page, .. }
            | Copying::Duplicate { page, .. }
            | Copying::Transformed { page, .. } => Some(*page),
            Copying::Items(_) | Copying::LayoutSpaces(_) | Copying::Macro3d { .. } => None,
        }
    }
}

/// The dialog an edit command asks its last value in.
#[derive(Debug, Clone, PartialEq)]
pub struct EditDialog {
    pub page: ObjectId,
    pub kind: EditAsk,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EditAsk {
    /// Scale about `origin` (GED-029 "Scale dialog with scaling factor").
    Scale { origin: Point, factor: f64 },
    /// Duplicate: `total` elements in all, each `offset` from the one before (GED-024).
    Duplicate { offset: Point, total: u32 },
    /// Grid (HDOC-021): the selected rectangles divided into rows and columns of lines.
    Grid { rows: u32, columns: u32 },
}

impl EditDialog {
    pub fn title(&self) -> &'static str {
        match self.kind {
            EditAsk::Scale { .. } => "Scale",
            EditAsk::Duplicate { .. } => "Duplicate",
            EditAsk::Grid { .. } => "Grid",
        }
    }
}

/// The dialog's contents; true when it closes.
pub fn edit_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut EditDialog,
) -> bool {
    egui::Grid::new("edit_ask")
        .num_columns(2)
        .show(ui, |ui| match &mut d.kind {
            EditAsk::Scale { factor, .. } => {
                let l = ui.label(i.tr("Scaling factor"));
                ui.add(
                    egui::DragValue::new(factor)
                        .speed(0.01)
                        .range(0.001..=1000.0),
                )
                .labelled_by(l.id);
                ui.end_row();
            }
            EditAsk::Duplicate { total, .. } => {
                let l = ui.label(i.tr("Number in all"));
                ui.add(egui::DragValue::new(total).range(2..=1000))
                    .labelled_by(l.id)
                    .on_hover_text(i.tr("The original counts: 5 makes 4 copies"));
                ui.end_row();
            }
            EditAsk::Grid { rows, columns } => {
                for (v, label) in [(rows, "Rows"), (columns, "Columns")] {
                    let l = ui.label(i.tr(label));
                    ui.add(egui::DragValue::new(v).range(1..=500))
                        .labelled_by(l.id);
                    ui.end_row();
                }
            }
        });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let done = match d.kind {
                EditAsk::Scale { origin, factor } => {
                    state.transform_elements(d.page, &Transform::scale(factor, origin), false)
                }
                EditAsk::Duplicate { offset, total } => state.duplicate(Copying::Duplicate {
                    page: d.page,
                    offset,
                    total,
                }),
                EditAsk::Grid { rows, columns } => state.grid_elements(d.page, rows, columns),
            };
            if let Err(e) = done {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// The inner lines dividing rectangle `r` into `rows` by `columns` equal cells, along its
/// own angle; none for any other shape.
pub(crate) fn grid_lines(r: &Shape, rows: u32, columns: u32) -> Vec<Shape> {
    let Shape::Rectangle {
        corner,
        width,
        height,
        angle,
    } = *r
    else {
        return Vec::new();
    };
    let (sin, cos) = angle.to_radians().sin_cos();
    let at =
        |u: f64, v: f64| Point::new(corner.x + u * cos - v * sin, corner.y + u * sin + v * cos);
    let mut out = Vec::new();
    for k in 1..rows.max(1) {
        let v = height * f64::from(k) / f64::from(rows);
        out.push(Shape::Line {
            a: at(0.0, v),
            b: at(width, v),
        });
    }
    for k in 1..columns.max(1) {
        let u = width * f64::from(k) / f64::from(columns);
        out.push(Shape::Line {
            a: at(u, 0.0),
            b: at(u, height),
        });
    }
    out
}

/// Why a construction command leaves a grouped element alone (GED-015).
pub(crate) const GROUPED: &str =
    "This element is in a group: ungroup it, switch Grouping off or hold Shift";

impl AppState {
    /// Commits element changes on `page` as one undoable step that also touches the page.
    pub(crate) fn commit_on_page(
        &mut self,
        page: ObjectId,
        label: String,
        changes: Vec<Change>,
    ) -> Result<(), String> {
        self.commit_on_page_with(page, label, changes, Vec::new())
    }

    /// [`Self::commit_on_page`] with `system` changes the user cannot make themselves
    /// (read-only properties, such as how a referenced file is stored, ADR-0013).
    pub(crate) fn commit_on_page_with(
        &mut self,
        page: ObjectId,
        label: String,
        changes: Vec<Change>,
        system: Vec<Change>,
    ) -> Result<(), String> {
        self.commit_copies_on_page(page, label, changes, system, Copied::default())
    }

    /// [`Self::commit_on_page_with`] for an edit inserting `copied` (ADR-0022).
    pub(crate) fn commit_copies_on_page(
        &mut self,
        page: ObjectId,
        label: String,
        changes: Vec<Change>,
        mut system: Vec<Change>,
        copied: Copied,
    ) -> Result<(), String> {
        if changes.is_empty() && system.is_empty() {
            return Ok(());
        }
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        system.extend(seized_core::page::touch(
            page,
            &self.editor(),
            self.env.now(),
        ));
        // DEV-033: with Shift, moved PLC points keep the plug and channel designations they
        // adopted, as they keep their full DTs.
        let mut changes = changes;
        if self.shift_held
            && let Some(s) = self.session()
        {
            let moved: Vec<ObjectId> = changes
                .iter()
                .filter(|c| matches!(c, Change::SetProp { key, .. } if key == seized_core::graphics::GEOMETRY_KEY))
                .map(Change::target)
                .collect();
            changes.extend(seized_core::plc::keep_designations(
                &s.doc,
                &moved,
                &self.completion(),
            ));
        }
        // PRE-022: a segment whose first placement goes is shown first by the next one.
        let gone: Vec<ObjectId> = changes
            .iter()
            .filter(|c| matches!(c, Change::Remove(_)))
            .map(Change::target)
            .collect();
        if let Some(s) = self.session() {
            system.extend(seized_core::segment_graphics::promote(&s.doc, &gone));
        }
        let changes = self.with_structures(page, changes, &copied)?;
        let edit = Edit {
            user: changes,
            system,
        };
        // ADR-0020: the components that adopted their DT follow the edit, in the same
        // step; with Shift held (a Shift move) they keep their full DT instead.
        let shift = self.shift_held;
        let completion = self.completion();
        // The mode chosen for this paste, or set by the command placing (an updated macro
        // or a generated PLC overview keeps its DTs), wins over the project's.
        let copy_mode = self.copy_mode();
        let settings = &self.settings;
        let p = self.project.as_mut().ok_or("no project is open")?;
        // ADR-0021: displayed DTs stay, full DTs follow pages and boxes, the same way.
        let mut before = if shift {
            Default::default()
        } else {
            seized_core::adoption::snapshot(&p.session.doc, page, &completion)
        };
        // ADR-0022: copies keep the displayed DT they had where they were copied from.
        before.extend(copied.note);
        let reports = copied.reports.clone();
        let device_names = copied.device_names.clone();
        p.session
            .commit_edit_then(&label, edit, |doc| {
                let mut derived = seized_core::adoption::refresh(doc, &before, &completion);
                // NUM-027, NUM-028: the copies' devices numbered in the structure they now
                // have, as the project, or the insertion mode chosen for this paste, says.
                // Managed auxiliary functions follow their main function instead.
                let numbered: Vec<ObjectId> = copied
                    .functions
                    .iter()
                    .copied()
                    .filter(|id| !copied.follow.iter().any(|(_, aux)| aux.contains(id)))
                    .collect();
                let renumbered = seized_core::numbering::renumber_copies(
                    doc,
                    &numbered,
                    &derived,
                    &completion.online,
                    copy_mode,
                );
                derived.extend(renumbered);
                // FLU-019: fluid copies after ISO 1219-2, by item or by circuit.
                if completion.online.fluid_media_code
                    && matches!(
                        copy_mode,
                        seized_core::numbering::CopyMode::Number
                            | seized_core::numbering::CopyMode::Flag
                    )
                {
                    let fluid: Vec<ObjectId> = numbered
                        .iter()
                        .copied()
                        .filter(|id| doc.get(*id).is_some_and(seized_core::fluid_tag::is_fluid))
                        .collect();
                    derived.extend(seized_core::fluid_tag::number_copies(
                        doc,
                        &fluid,
                        completion.online.fluid_number_circuit,
                    ));
                }
                derived.extend(seized_core::function::follow_mains(
                    doc,
                    &derived,
                    &copied.follow,
                ));
                // PRE-052: container connection points belong to the container they lie in,
                // wherever they or the container go.
                derived.extend(seized_core::piping::assign_flanges(doc, page));
                // TRM-004: pasted terminals go to the end of their sorted strip.
                let positions = seized_core::terminal::positions_for_pasted(
                    doc,
                    &copied.functions,
                    &derived,
                    &completion,
                );
                derived.extend(positions);
                derived
            })
            .map_err(|e| e.to_string())?;
        // NUM-028: "do not modify" reports the duplicates it made in the message log, as
        // the paste left the devices, in the same step.
        if copy_mode == seized_core::numbering::CopyMode::Keep {
            let messages = {
                let ctx = seized_core::check::CheckContext {
                    doc: &p.session.doc,
                    completion: &completion,
                    settings,
                    pages: None,
                    objects: Some(copied.functions.clone()),
                };
                seized_core::check::insertion_duplicates(&ctx)
            };
            p.session
                .amend_last(&label, messages)
                .map_err(|e| e.to_string())?;
        }
        let orphans =
            seized_core::adoption::orphans(&p.session.doc, &before, &completion.inheritance);
        if orphans > 0 {
            self.status = format!(
                "{orphans} {}",
                self.i18n.tr("component(s) found no DT to adopt")
            );
        }
        self.pasted_reports(&label, &reports, &device_names)
    }

    /// RPT-017: the embedded reports pasted with devices belong to the pasted devices: the
    /// devices they select are renamed to the copies' DTs, in the paste's step; then each
    /// is updated at once.
    fn pasted_reports(
        &mut self,
        label: &str,
        reports: &[ObjectId],
        device_names: &[(ObjectId, Vec<String>)],
    ) -> Result<(), String> {
        if reports.is_empty() {
            return Ok(());
        }
        let c = self.completion();
        let changes: Vec<Change> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let mut names = std::collections::HashMap::new();
            for (copy, old) in device_names {
                let Some(o) = doc.get(*copy) else { continue };
                let new = [
                    seized_core::function::Function(o).device_key(&c),
                    seized_core::device_tag::shown(doc, o, &c),
                ];
                for (from, to) in old.iter().zip(new) {
                    names.entry(from.clone()).or_insert(to);
                }
            }
            reports
                .iter()
                .filter_map(|b| doc.get(*b))
                .filter_map(|b| seized_core::report::renamed_selection(b, &names))
                .collect()
        };
        if !changes.is_empty() {
            self.project
                .as_mut()
                .ok_or("no project is open")?
                .session
                .amend_last(label, changes)
                .map_err(|e| e.to_string())?;
        }
        self.update_reports(reports)
    }

    /// `elements` and the groups and blocks above them that copies take along: all of them
    /// with Grouping on, else blocks only (ADR-0011; GED-025: copies lose membership).
    pub(crate) fn with_groups(&self, elements: &[Object]) -> Vec<Object> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return elements.to_vec();
        };
        let grouping = self.settings.bool(seized_core::groups::GROUPING_SETTING);
        let mut out = elements.to_vec();
        out.extend(
            seized_core::groups::groups_of(doc, elements.iter().map(|o| o.id), grouping)
                .into_iter()
                .cloned(),
        );
        out
    }

    /// What copying `elements` takes (ADR-0022): them with their groups and blocks, and the
    /// unplaced auxiliary functions of the main functions among them that manage theirs
    /// (DEV-065); and the components' DTs as displayed where they are.
    pub(crate) fn copy_set(
        &self,
        elements: &[Object],
    ) -> (Vec<Object>, seized_core::adoption::Snapshot) {
        let mut objects = self.with_groups(elements);
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return (objects, Default::default());
        };
        let ids: Vec<ObjectId> = elements.iter().map(|o| o.id).collect();
        let auxiliaries =
            seized_core::function::with_managed_auxiliaries(doc, &ids, &self.completion());
        objects.extend(
            auxiliaries
                .iter()
                .filter(|id| !ids.contains(id))
                .filter_map(|id| doc.get(*id))
                .cloned(),
        );
        // What belongs to them without a place of its own (a function's part references,
        // ADR-0065) goes along, as it does when pages are copied.
        let mut have: std::collections::HashSet<ObjectId> = objects.iter().map(|o| o.id).collect();
        let mut k = 0;
        while k < objects.len() {
            let below: Vec<Object> = doc
                .children(objects[k].id)
                .filter(|c| graphics::shape_of(c).is_none() && have.insert(c.id))
                .cloned()
                .collect();
            objects.extend(below);
            k += 1;
        }
        // RPT-017: an embedded report of the copied objects goes along.
        let blocks: Vec<Object> = seized_core::report::embedded_blocks_of(doc, &objects)
            .into_iter()
            .cloned()
            .collect();
        objects.extend(blocks);
        // PRE-056: the segments they show go along.
        objects.extend(seized_core::segment_carry::with(doc, &objects));
        let note = seized_core::adoption::note(doc, elements, &self.completion());
        (objects, note)
    }

    /// `changes` to `page` with what follows for the pre-planning: the segments of `copied`
    /// sorted into the structure (PRE-054, PRE-056), and the segments of moved boxes and
    /// polylines (PRE-009, PRE-022).
    fn with_structures(
        &self,
        page: ObjectId,
        changes: Vec<Change>,
        copied: &Copied,
    ) -> Result<Vec<Change>, String> {
        use seized_core::segment_carry as carry;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let moved: Vec<ObjectId> = changes
            .iter()
            .filter(|c| matches!(c, Change::SetProp { key, .. } if key == graphics::GEOMETRY_KEY))
            .map(Change::target)
            .filter(|id| doc.get(*id).is_some_and(seized_core::segment_graphics::is))
            .collect();
        if moved.is_empty() && copied.structures.is_empty() {
            return Ok(changes);
        }
        let mut draft = seized_core::draft::Draft::new(doc);
        let loops = seized_core::pct::Numbering::from_settings(&self.settings);
        // What goes away does so first: a segment placed there only is placed anew.
        let (removals, mut rest): (Vec<Change>, Vec<Change>) = changes
            .into_iter()
            .partition(|c| matches!(c, Change::Remove(_)));
        draft.apply(removals);
        for s in &copied.structures {
            let (copies, others): (Vec<Change>, Vec<Change>) = rest
                .into_iter()
                .partition(|c| s.copies.contains(&c.target()));
            rest = others;
            let (to, number) = match &self.sorting {
                Some(Sorting::Chosen { to, number }) => (to.clone(), *number),
                _ => {
                    let below = self.structure_around(page, &copies);
                    (carry::propose(draft.doc(), &s.objects, below), true)
                }
            };
            let done = carry::insert(draft.doc(), &s.objects, &to, number, copies, &loops)?;
            draft.apply(done);
        }
        draft.apply(rest);
        let follow = seized_core::segment_graphics::follow(doc, draft.doc(), page, &moved)?;
        draft.apply(follow);
        // PRE-028: what a moved box takes to another structure is numbered there.
        Ok(seized_core::planning_update::with_moved_tags(
            doc,
            draft.into_changes(),
            &self.completion(),
        ))
    }

    /// Where the segments among `objects` go whose copies `changes` insert on `page`: with
    /// `stands`, the macro's structure is that segment's (PRE-029), on P&I pages as far as
    /// it can be told.
    fn proposed_structure(
        &self,
        page: ObjectId,
        objects: &[Object],
        changes: &[Change],
        stands: Option<ObjectId>,
    ) -> Result<std::collections::BTreeMap<ObjectId, seized_core::segment_tree::Destination>, String>
    {
        use seized_core::segment_carry as carry;
        let doc = &self.session().ok_or("no project is open")?.doc;
        match stands {
            Some(seg) if self.is_pid_page(page) => {
                Ok(carry::onto(doc, objects, seg).unwrap_or_default())
            }
            Some(seg) => carry::onto(doc, objects, seg),
            None => Ok(carry::propose(
                doc,
                objects,
                self.structure_around(page, changes),
            )),
        }
    }

    /// The segment what `copies` insert on `page` goes below (PRE-022, PRE-043): the one of
    /// the innermost box around them all, else the page's structure segment.
    fn structure_around(&self, page: ObjectId, copies: &[Change]) -> Option<ObjectId> {
        use seized_core::segment_graphics as sg;
        let doc = &self.session()?.doc;
        let r = copies
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o) if o.parent == Some(page) => graphics::shape_of(o),
                _ => None,
            })
            .map(Shape::bounds)
            .reduce(seized_geom::Rect::union)?;
        sg::container(doc, page, &Shape::rect(r.min, r.max), None)
            .and_then(sg::segment_of)
            .or_else(|| sg::page_segment(doc, page))
    }

    /// Copies of `objects` on `page`, each element as `f` gives it (ADR-0022): unplaced
    /// auxiliary functions among them copied unplaced, to follow their main function's copy;
    /// structure blocks this project does not use dropped (PRJ-034); `note`, the components'
    /// DTs by the originals' ids, carried over to the copies. The new elements' ids, the
    /// changes inserting everything and what to commit them with.
    pub(crate) fn copies(
        &self,
        objects: &[Object],
        note: &seized_core::adoption::Snapshot,
        page: ObjectId,
        f: impl Fn(&Object) -> Option<(Shape, Vec<(&'static str, Value)>)>,
    ) -> Result<(Vec<ObjectId>, Vec<Change>, Copied), String> {
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        let all = objects;
        let drawn: Vec<Object> = all
            .iter()
            .filter(|o| !seized_core::segment_carry::is_carried(o, all))
            .cloned()
            .collect();
        let objects = drawn.as_slice();
        // RPT-017: embedded reports going along become new blocks on `page`, their forms'
        // origins moved as the elements are.
        let mut reports: Vec<(ObjectId, Object)> = Vec::new();
        for b in objects
            .iter()
            .filter(|o| o.class == seized_core::report::BLOCK_CLASS)
        {
            let moved = |at: Point| {
                let mut probe = Object::new(seized_core::props::class::GRAPHICAL_ELEMENT);
                probe.props.insert_raw(
                    graphics::GEOMETRY_KEY,
                    0,
                    Value::Shape(Shape::Point { at }),
                );
                match f(&probe) {
                    Some((Shape::Point { at }, _)) => at,
                    _ => at,
                }
            };
            reports.push((
                b.id,
                seized_core::report::travelling_copy(b, root, page, moved),
            ));
        }
        let objects: Vec<Object> = objects
            .iter()
            .filter(|o| o.class != seized_core::report::BLOCK_CLASS)
            .cloned()
            .collect();
        let objects = objects.as_slice();
        // Placed copies lose the blocks this project's device structures do not use in the
        // refresh after pasting (ADR-0023); unplaced ones here.
        let (mut pairs, mut changes) = graphics::copy_elements(objects, page, f);
        let elements = pairs.iter().map(|(_, copy)| *copy).collect();
        let groups = seized_core::function::managed_groups(objects);
        let auxiliaries: Vec<Object> = objects
            .iter()
            .filter(|o| groups.iter().any(|(_, a)| a.contains(&o.id)))
            .cloned()
            .collect();
        let (aux_pairs, aux_changes) =
            seized_core::component::unplaced_copies(&auxiliaries, root, &self.completion());
        pairs.extend(aux_pairs);
        changes.extend(aux_changes);
        // The copied objects' own data without a place (part references): below their
        // parents' copies.
        let mut copied_ids: std::collections::HashMap<ObjectId, ObjectId> =
            pairs.iter().copied().collect();
        loop {
            let next: Vec<(ObjectId, Object)> = objects
                .iter()
                .filter(|o| !copied_ids.contains_key(&o.id) && graphics::shape_of(o).is_none())
                .filter_map(|o| {
                    let parent = copied_ids.get(&o.parent?)?;
                    let mut c = o.clone();
                    c.id = ObjectId::new();
                    c.parent = Some(*parent);
                    seized_core::protection::strip_for_copy(&mut c);
                    Some((o.id, c))
                })
                .collect();
            if next.is_empty() {
                break;
            }
            for (old, c) in next {
                copied_ids.insert(old, c.id);
                pairs.push((old, c.id));
                changes.push(Change::Insert(c));
            }
        }
        // DEV-061: copied terminals may lose their manual saddle jumpers.
        if self
            .settings
            .bool(seized_core::function::DROP_JUMPERS_SETTING)
        {
            for c in &mut changes {
                if let Change::Insert(o) = c
                    && seized_core::function::Function::of(o).is_some_and(|f| {
                        f.definition().is_some_and(|d| {
                            d.report == seized_core::function_definitions::ReportRole::Terminal
                        })
                    })
                {
                    let slots: Vec<(String, u16)> = o
                        .props
                        .iter()
                        .filter(|(k, _, _)| seized_core::function::MANUAL_JUMPER_KEYS.contains(k))
                        .map(|(k, s, _)| (k.to_string(), s))
                        .collect();
                    for (k, s) in slots {
                        o.props.remove(&k, s);
                    }
                }
            }
        }
        let map: std::collections::HashMap<ObjectId, ObjectId> = pairs.into_iter().collect();
        // ADR-0087: a copied macro box's assigned objects are their copies. ADR-0088: so are a
        // copied placeholder's; what it binds of its page goes to the copy's page, of the
        // project stays.
        let sources: std::collections::HashMap<ObjectId, ObjectId> =
            map.iter().map(|(from, to)| (*to, *from)).collect();
        for c in &mut changes {
            if let Change::Insert(o) = c {
                seized_core::macro_box::remap_members(o, &map);
                seized_core::multi_line::remap_pairs(o, &map);
                if seized_core::placeholder::is(o) {
                    let from_page = sources
                        .get(&o.id)
                        .and_then(|src| objects.iter().find(|x| x.id == *src))
                        .and_then(|x| x.parent);
                    let mut with_page = map.clone();
                    if let Some(fp) = from_page {
                        with_page.insert(fp, page);
                    }
                    let data =
                        seized_core::placeholder::Data::of(o).remapped(&with_page, |id| id == root);
                    o.props.insert_raw(
                        seized_core::placeholder::DATA_KEY,
                        0,
                        Value::Text(data.to_text()),
                    );
                }
            }
        }
        let mut device_names = Vec::new();
        if !reports.is_empty() {
            let blocks: std::collections::HashMap<String, String> = reports
                .iter()
                .map(|(old, new)| (old.to_string(), new.id.to_string()))
                .collect();
            for c in &mut changes {
                if let Change::Insert(o) = c
                    && let Some(b) = blocks.get(o.text(seized_core::report::EMBEDDED_BLOCK_KEY))
                {
                    o.props.insert_raw(
                        seized_core::report::EMBEDDED_BLOCK_KEY,
                        0,
                        Value::Text(b.clone()),
                    );
                }
            }
            // The names a report may select the originals' devices by: the full DT, and
            // the shown one where the original is in this project.
            let c = self.completion();
            let doc = self.session().map(|s| &s.doc);
            for o in objects
                .iter()
                .filter(|o| o.class == seized_core::function::CLASS)
            {
                let Some(copy) = map.get(&o.id) else { continue };
                let mut names = vec![seized_core::function::Function(o).device_key(&c)];
                if let Some(d) = doc.filter(|d| d.get(o.id).is_some()) {
                    names.push(seized_core::device_tag::shown(d, o, &c));
                }
                device_names.push((*copy, names));
            }
        }
        changes.extend(reports.iter().map(|(_, b)| Change::Insert(b.clone())));
        let follow = groups
            .into_iter()
            .filter_map(|(main, aux)| {
                Some((
                    *map.get(&main)?,
                    aux.iter().filter_map(|a| map.get(a).copied()).collect(),
                ))
            })
            .collect();
        let mut copied = Copied {
            note: note.for_copies(&map),
            follow,
            functions: map.values().copied().collect(),
            map,
            reports: reports.iter().map(|(_, b)| b.id).collect(),
            device_names,
            structures: Vec::new(),
        };
        if drawn.len() < all.len() {
            copied.structures.push(Structure {
                objects: all.to_vec(),
                copies: copied.functions.iter().copied().collect(),
            });
        }
        Ok((elements, changes, copied))
    }

    /// The selected elements on `page`, in selection order.
    pub(crate) fn selected_elements(&self, page: ObjectId) -> Vec<Object> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        if self.element_selection.page != Some(page) {
            return Vec::new();
        }
        self.element_selection
            .ids
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|o| graphics::is_element(o))
            .cloned()
            .collect()
    }

    /// The geometry of the selected elements on `page`.
    pub fn selected_shapes(&self, page: ObjectId) -> Vec<Shape> {
        self.selected_elements(page)
            .iter()
            .filter_map(graphics::shape_of)
            .cloned()
            .collect()
    }

    /// Whether elements are selected on the page the editor shows.
    pub fn has_element_selection(&self) -> bool {
        self.selected_page
            .is_some_and(|p| self.element_selection.page == Some(p))
            && !self.element_selection.is_empty()
    }

    /// Whether clipboard commands go to the editor's elements rather than to pages: the
    /// editor was worked in last (the navigator takes the keys back when clicked).
    pub fn editor_has_keys(&self) -> bool {
        self.canvas.has_keys && self.selected_page.is_some()
    }

    /// Del: removes the selected elements; undo restores them (GED-024).
    pub fn delete_elements(&mut self) -> Result<(), String> {
        self.delete_elements_with(Vec::new())
    }

    /// [`Self::delete_elements`] with `extra` changes in the same step (ADR-0104: the
    /// interruption points a smart connect cut leaves).
    fn delete_elements_with(&mut self, extra: Vec<Change>) -> Result<(), String> {
        let Some(page) = self.element_selection.page else {
            return Ok(());
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut selected: Vec<ObjectId> =
            self.selected_elements(page).iter().map(|o| o.id).collect();
        // HDOC-004: a raster or a print frame goes with what shows it.
        selected.extend(seized_core::harness_board::removed_with(
            doc, page, &selected,
        ));
        // DEV-065: a main function managing its unplaced auxiliaries takes them along.
        let removed: std::collections::HashSet<ObjectId> =
            seized_core::function::with_managed_auxiliaries(doc, &selected, &self.completion())
                .into_iter()
                .collect();
        // DEV-063/064: a protected placed function only returns its placement; a protected
        // unplaced auxiliary stays.
        let all: Vec<ObjectId> = removed.iter().copied().collect();
        let (mut unplaced, rest) = seized_core::protection::split_deletion(doc, &all);
        // FUN-030: an auxiliary function of its part's device definition returns unplaced
        // with the template's data.
        let rest_ids: Vec<ObjectId> = rest.clone();
        let (returning, reset) =
            seized_core::device_insert::returning(doc, &rest_ids, &self.completion());
        unplaced.extend(returning.iter().copied());
        let rest: std::collections::HashSet<ObjectId> = rest
            .into_iter()
            .filter(|id| !returning.contains(id))
            .filter(|id| !doc.get(*id).is_some_and(seized_core::protection::device))
            .collect();
        // Groups and blocks left without members go too (ADR-0011).
        let gone: std::collections::HashSet<ObjectId> =
            rest.iter().chain(&unplaced).copied().collect();
        let emptied = seized_core::groups::emptied(doc, page, &gone);
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        // The placement's symbol reference is read-only to users: Seized Schematic removes it.
        let mut unplace = seized_core::component::unplace(doc, root, &unplaced);
        unplace.extend(reset);
        // P3D-049: a model view goes with what it drew.
        let is_view = |id: &&ObjectId| {
            doc.get(**id)
                .is_some_and(|o| o.class == seized_core::model_view::CLASS)
        };
        let drawn: Vec<ObjectId> = rest
            .iter()
            .filter(is_view)
            .flat_map(|id| seized_core::model_view::generated(doc, *id))
            .map(|o| o.id)
            .filter(|id| !rest.contains(id))
            .collect();
        let changes = rest
            .into_iter()
            .chain(drawn)
            .chain(emptied)
            .map(Change::Remove)
            .chain(extra)
            .collect();
        let label = self.i18n.tr("Delete elements").to_string();
        let shown = seized_core::segment_graphics::placed_segments(doc, &all);
        self.commit_on_page_with(page, label, changes, unplace)?;
        self.element_selection.clear();
        // PRE-022: the segments stay; those shown nowhere any more may go too.
        if let Some(s) = self.session() {
            let left = seized_core::segment_graphics::unplaced(&s.doc, &shown);
            self.unplaced_segments = (!left.is_empty()).then_some(left);
        }
        Ok(())
    }

    /// Moves, rotates, mirrors or scales the selection by `t`; with `copy` the originals
    /// stay and transformed copies are added and selected (GED-024, GED-029).
    /// Flip (HDOC-042): the selection mirrored across the vertical (horizontal) or
    /// horizontal axis through the middle of what it covers.
    pub fn flip_elements(&mut self, page: ObjectId, horizontal: bool) -> Result<(), String> {
        let r = self
            .selected_elements(page)
            .iter()
            .filter_map(seized_core::graphics::shape_of)
            .map(seized_geom::Shape::bounds)
            .reduce(seized_geom::Rect::union)
            .ok_or("Select what to flip")?;
        let c = seized_geom::Point::new((r.min.x + r.max.x) / 2.0, (r.min.y + r.max.y) / 2.0);
        let d = if horizontal {
            seized_geom::Point::new(0.0, 1.0)
        } else {
            seized_geom::Point::new(1.0, 0.0)
        };
        self.transform_elements(page, &seized_geom::Transform::mirror(c, c + d), false)
    }

    /// Moves, turns, flips, scales or, with `copy`, copies the selected elements by `t`. On a
    /// harness drawing what comes from the harness keeps to the harness (HDOC-042).
    pub fn transform_elements(
        &mut self,
        page: ObjectId,
        t: &Transform,
        copy: bool,
    ) -> Result<(), String> {
        if !copy && let Some(done) = self.transform_board(page, t) {
            return done;
        }
        self.transform_page_elements(page, t, copy)
    }

    pub(crate) fn transform_page_elements(
        &mut self,
        page: ObjectId,
        t: &Transform,
        copy: bool,
    ) -> Result<(), String> {
        // GED-047: QR codes cannot be rotated or flipped.
        if t.turns()
            && self
                .selected_elements(page)
                .iter()
                .any(|o| o.class == seized_core::props::class::QR_CODE)
        {
            return Err(self
                .i18n
                .tr("QR codes cannot be rotated or flipped")
                .to_string());
        }
        // GED-014: symbols turn in 90° steps and flip across horizontal or vertical axes.
        if t.turns()
            && self.selected_elements(page).iter().any(|o| {
                seized_core::component::SymbolRef::of(o)
                    .is_some_and(|r| seized_core::component::variant_after(r.variant, t).is_none())
            })
        {
            return Err(self
                .i18n
                .tr("Symbols turn in 90° steps and flip across horizontal or vertical axes")
                .to_string());
        }
        // P3D-058: the property texts of a model view are moved for its next updates.
        let texts = self.selected_view_texts(page);
        if !copy && !t.turns() && !texts.is_empty() {
            return self.move_view_texts(page, &texts, t.apply(Point::ORIGIN));
        }
        let label = if copy {
            "Copy elements"
        } else {
            "Edit elements"
        };
        // GED-029: texts also scale their font size and turn. GED-014: symbols take the
        // variant of their new orientation.
        let layers =
            seized_core::layers::Layers::of(&self.session().ok_or("no project is open")?.doc);
        self.rewrite_selection(page, label, copy, |o| {
            let shape = graphics::shape_of(o)?.transform(t);
            let mut props = seized_core::text::transform_props(o, layers.of_element(o), t);
            if let Some(r) = seized_core::component::SymbolRef::of(o) {
                let v = seized_core::component::variant_after(r.variant, t)?;
                props.push((
                    seized_core::component::VARIANT_KEY,
                    seized_core::value::Value::Text(v.label().into()),
                ));
            }
            // MD-055: a guide rail's direction turns along.
            props.extend(seized_core::outline_page::transform_props(o, t));
            Some((shape, props))
        })
    }

    /// Cut off (GED-015): the section of the graphical element clicked at `p` goes, up to
    /// its crossings with the page's other graphical elements and its corners and ends.
    /// What is left keeps the element (and its format); a second piece is a copy of it.
    pub fn cut_off(&mut self, page: ObjectId, p: Point, tol: f64) -> Result<(), String> {
        let content = self.page_content(page).ok_or("the page no longer exists")?;
        let Some(hit) = content.hit(p, tol).filter(|it| it.text.is_none()) else {
            return Ok(());
        };
        if self.locked_in_group(hit.id) {
            self.status = self.i18n.tr(GROUPED).to_string();
            return Ok(());
        }
        let others: Vec<Shape> = content
            .items
            .iter()
            .filter(|it| it.id != hit.id && it.text.is_none())
            .map(|it| it.shape.clone())
            .collect();
        let Some(left) = seized_geom::cut_off(&hit.shape, p, &others) else {
            self.status = self.i18n.tr("This element cannot be cut off").to_string();
            return Ok(());
        };
        let o = self
            .session()
            .and_then(|s| s.doc.get(hit.id))
            .cloned()
            .ok_or("the element no longer exists")?;
        let mut left = left.into_iter();
        let mut changes = vec![match left.next() {
            Some(first) => graphics::set_shape(o.id, first),
            None => Change::Remove(o.id),
        }];
        changes.extend(left.map(|rest| graphics::copy_element(&o, page, rest).1));
        let label = self.i18n.tr("Cut off").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Stretch (GED-029): element points of the page's elements inside `window` move by
    /// `d`; elements wholly inside move as a whole.
    pub fn stretch_elements(
        &mut self,
        page: ObjectId,
        window: Rect,
        d: Point,
    ) -> Result<(), String> {
        let Some(content) = self.page_content(page) else {
            return Ok(());
        };
        let mut changes: Vec<_> = content
            .items
            .iter()
            .filter(|it| it.shape.crosses(window))
            .map(|it| (it.id, &it.shape, it.shape.stretch(window, d)))
            // Shapes that stay as they are (a circle partly in the window) are left alone.
            .filter(|(_, old, new)| *old != new)
            .map(|(id, _, new)| graphics::set_shape(id, new))
            .collect();
        // GED-066: a help line's end dragged along it sets how far the help lines extend
        // past the dimension line (in mm at 1:1, as the Lines section has it).
        let scale = self
            .session()
            .and_then(|s| s.doc.get(page))
            .map_or(1.0, |o| seized_core::page::PageRef(o).scale());
        for it in &content.items {
            let Some((look, _)) = &it.dim else { continue };
            let Some((start, end)) = look
                .parts
                .iter()
                .flat_map(|p| p.help.iter().copied())
                .find(|(a, b)| window.contains(*b) && !window.contains(*a))
            else {
                continue;
            };
            let along = (end - start) * (1.0 / start.distance(end).max(1e-9));
            let Some(o) = self.session().and_then(|s| s.doc.get(it.id)) else {
                continue;
            };
            let old = seized_core::format::number(o, seized_core::dimension::EXTENSION_KEY)
                .unwrap_or(2.0);
            let new = (old + d.dot(along) / scale.max(1e-9)).max(0.0);
            changes.push(seized_core::command::Change::SetProp {
                id: it.id,
                key: seized_core::dimension::EXTENSION_KEY.into(),
                slot: 0,
                value: Some(seized_core::value::Value::Coord(new)),
            });
        }
        let label = self.i18n.tr("Stretch elements").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Duplicate (GED-024): `total` in all, the original included, each copy `offset` on
    /// from the one before.
    pub fn duplicate_elements(
        &mut self,
        page: ObjectId,
        offset: Point,
        total: u32,
    ) -> Result<(), String> {
        let (originals, note) = self.copy_set(&self.selected_elements(page));
        let mut changes = Vec::new();
        let mut ids = Vec::new();
        let mut copied = Copied::default();
        for n in 1..total {
            let t = Transform::translate(offset * f64::from(n));
            let (new, c, more) = self.copies(&originals, &note, page, |o| {
                Some((graphics::shape_of(o)?.transform(&t), Vec::new()))
            })?;
            ids.extend(new);
            changes.extend(c);
            copied.extend(more);
        }
        let label = self.i18n.tr("Duplicate elements").to_string();
        self.commit_copies_on_page(page, label, changes, Vec::new(), copied)?;
        self.element_selection.ids = ids.into_iter().collect();
        Ok(())
    }

    /// Replaces the geometry of each selected element by `f` of it, or adds copies.
    pub(crate) fn rewrite_selection(
        &mut self,
        page: ObjectId,
        label: &str,
        copy: bool,
        f: impl Fn(&Object) -> Option<(Shape, Vec<(&'static str, Value)>)>,
    ) -> Result<(), String> {
        let elements = self.with_view_contents(self.selected_elements(page));
        let label = self.i18n.tr(label).to_string();
        if copy {
            let (objects, note) = self.copy_set(&elements);
            let (ids, changes, copied) = self.copies(&objects, &note, page, f)?;
            self.commit_copies_on_page(page, label, changes, Vec::new(), copied)?;
            self.element_selection.ids = ids.into_iter().collect();
            return Ok(());
        }
        // GED-031: a docked text follows its main text. Alone it stays as it is; with its
        // main text its own insertion point, where it returns when undocked, goes along.
        let selected: std::collections::HashSet<ObjectId> = elements.iter().map(|o| o.id).collect();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        for o in &elements {
            if seized_core::text::docked_to(o)
                .is_some_and(|main| doc.get(main).is_some() && !selected.contains(&main))
            {
                continue;
            }
            let Some((new, props)) = f(o) else {
                continue;
            };
            changes.push(graphics::set_shape(o.id, new));
            changes.extend(props.into_iter().map(|(k, v)| Change::set(o.id, k, v)));
        }
        self.commit_on_page(page, label, changes)
    }

    /// Copy or cut the selected elements to the element clipboard (GED-024: one clipboard;
    /// each copy overwrites it).
    pub fn copy_elements(&mut self, cut: bool) -> Result<(), String> {
        let has = self
            .element_selection
            .page
            .is_some_and(|page| !self.selected_elements(page).is_empty());
        if !has {
            return Err("no elements are selected".into());
        }
        // GED-024: with several clipboards, each gets a description first, unless the user
        // asks for none (MAC-025).
        if self.describes_clips() {
            self.dialog = Some(Dialog::ClipDescription(crate::clipboard::DescribeClip {
                cut,
                ..Default::default()
            }));
            return Ok(());
        }
        self.store_clip(cut, String::new())
    }

    /// Puts the selected elements on the clipboard (GED-024), under `description` with
    /// several clipboards; their texts go to the system clipboard too, for other programs
    /// (GED-009). `cut` removes them.
    pub fn store_clip(&mut self, cut: bool, description: String) -> Result<(), String> {
        let Some(page) = self.element_selection.page else {
            return Err("no elements are selected".into());
        };
        let elements = self.selected_elements(page);
        if elements.is_empty() {
            return Err("no elements are selected".into());
        }
        let n = elements.len();
        // The groups go along, so cut and paste keep them (ADR-0011); the DTs as displayed
        // here, so pasted components keep them (ADR-0022).
        let (objects, dts) = self.copy_set(&elements);
        let clip = crate::clipboard::Elements {
            objects,
            dts,
            smart: None,
        };
        self.put_elements(description, clip, Some(page));
        if cut {
            let (smart, points) = self.smart_cut(page, &elements)?;
            if let Some(clip) = self.clipboards.current_mut() {
                clip.smart = smart;
            }
            self.delete_elements_with(points)?;
        }
        self.status = format!(
            "{n} {}",
            self.i18n.tr(if cut {
                "element(s) cut"
            } else {
                "element(s) copied"
            })
        );
        Ok(())
    }

    /// Smart connect's part of cutting `elements` from `page` (CON-037, ADR-0104): with the
    /// mode on, an interruption point on the source page for each autoconnect line leading
    /// out of them, named by the project's settings; and what the paste needs to continue
    /// the lines.
    fn smart_cut(
        &self,
        page: ObjectId,
        elements: &[seized_core::object::Object],
    ) -> Result<(Option<crate::clipboard::SmartCut>, Vec<Change>), String> {
        use seized_core::smart_connect as sc;
        if !self.settings.bool(sc::SETTING) {
            return Ok((None, Vec::new()));
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let cut: std::collections::HashSet<ObjectId> = elements.iter().map(|o| o.id).collect();
        let lines = sc::cut_lines(doc, page, &cut);
        if lines.is_empty() {
            return Ok((None, Vec::new()));
        }
        let trade = sc::trade_of(doc, page);
        let names = sc::Naming::of(&self.settings, trade).next_free(doc, lines.len());
        let planned: Vec<sc::Planned> = lines
            .iter()
            .zip(&names)
            .map(|(l, name)| sc::Planned {
                at: l.outside.at,
                direction: l.outside.direction,
                limit: (l.inside.at - l.outside.at).length(),
                name: name.clone(),
            })
            .collect();
        let scheme = sc::scheme(&self.settings, trade);
        let changes = sc::place(doc, page, &planned, &scheme, sc::Side::Source)?;
        let ends = lines
            .iter()
            .zip(names)
            .map(|(l, name)| (l.inside.object, l.inside.point, name))
            .collect();
        Ok((
            Some(crate::clipboard::SmartCut {
                project: p.path.clone(),
                ends,
            }),
            changes,
        ))
    }

    /// Smart connect's part of pasting on `page` (CON-037, ADR-0104): when the clipboard
    /// holds a cut of this project and the paste keeps DTs ("do not modify"), each cut end
    /// among the inserted copies gets an interruption point of the name left at the source,
    /// out along its direction and facing it. The cut is used once.
    fn smart_paste(
        &mut self,
        page: ObjectId,
        changes: &[Change],
        copied: &Copied,
    ) -> Result<Vec<Change>, String> {
        use seized_core::smart_connect as sc;
        let keep = self.paste_mode == Some(seized_core::numbering::CopyMode::Keep)
            || (self.paste_mode.is_none()
                && self.completion().online.copy_mode == seized_core::numbering::CopyMode::Keep);
        if !keep {
            return Ok(Vec::new());
        }
        let Some(cut) = self.clipboards.current_mut().and_then(|c| c.smart.take()) else {
            return Ok(Vec::new());
        };
        let p = self.project.as_ref().ok_or("no project is open")?;
        // Connections and references never cross projects.
        if cut.project != p.path {
            return Ok(Vec::new());
        }
        let doc = &p.session.doc;
        let inserted: Vec<&seized_core::object::Object> = changes
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o) => Some(o),
                _ => None,
            })
            .collect();
        let mut planned = Vec::new();
        for (original, point, name) in &cut.ends {
            let Some(copy) = copied
                .map
                .get(original)
                .and_then(|id| inserted.iter().find(|o| o.id == *id))
            else {
                continue;
            };
            // The copy's points as placed: the one the line left from.
            let Some(at) = seized_core::connection::object_points(doc, copy)
                .into_iter()
                .find(|q| q.point == *point)
            else {
                continue;
            };
            planned.push(sc::Planned {
                at: at.at,
                direction: at.direction,
                limit: f64::INFINITY,
                name: name.clone(),
            });
        }
        let scheme = sc::scheme(&self.settings, sc::trade_of(doc, page));
        sc::place(doc, page, &planned, &scheme, sc::Side::Target)
    }

    /// Paste: the clipboard follows the cursor until a point is picked, on this page or
    /// another (GED-024).
    pub fn paste_elements(&mut self) -> Result<(), String> {
        // A drawing whose insertion was cancelled is not pasted.
        self.inserting = None;
        // GED-024: with several clipboards, which one.
        if self.settings.bool(crate::clipboard::MULTIPLE_SETTING)
            && self.clipboards.list().len() > 1
        {
            self.dialog = Some(Dialog::ChooseClip(crate::clipboard::ChooseClip::new(
                false,
                self.clipboards.list().len() - 1,
            )));
            return Ok(());
        }
        self.place_chosen_clip()
    }

    /// The chosen clipboard follows the cursor until a point is picked (GED-024).
    pub fn place_chosen_clip(&mut self) -> Result<(), String> {
        // A new paste chooses its insertion mode anew (NUM-027).
        self.paste_mode = None;
        if self.sorting != Some(Sorting::Proposed) {
            self.sorting = None;
        }
        let anchor = self
            .placing()
            .into_iter()
            .flatten()
            .filter_map(graphics::shape_of)
            .map(Shape::bounds)
            .reduce(Rect::union)
            .ok_or("the clipboard holds no elements")?
            .min;
        self.start_tool(Tool::Place {
            anchor,
            align: Align::Free,
        });
        Ok(())
    }

    /// What the Place command places: a drawing being inserted (PAGE-030), else the
    /// clipboard.
    pub(crate) fn placing(&self) -> Option<&Vec<seized_core::object::Object>> {
        self.inserting
            .as_ref()
            .map(|i| &i.objects)
            .or(self.clipboards.current().map(|c| &c.objects))
    }

    /// Inserts the clipboard (or the elements being inserted, PAGE-030) on `page`, moved by
    /// `offset`; the copies become the selection.
    pub(crate) fn place_clipboard(&mut self, page: ObjectId, offset: Point) -> Result<(), String> {
        // NUM-028: "with prompt" asks once per paste; further clicks reuse the answer.
        let online = self.completion().online;
        let drawing = self
            .inserting
            .as_ref()
            .is_some_and(|i| i.kind == crate::macro_ui::InsertKind::Drawing);
        if !drawing
            && online.copy_mode == seized_core::numbering::CopyMode::Prompt
            && self.paste_mode.is_none()
        {
            self.ask_insertion_mode(Copying::Paste { page, offset });
            return Ok(());
        }
        let t = Transform::translate(offset);
        // A drawing is placed once; a macro until the tool is cancelled (ADR-0086).
        let inserting = if drawing {
            self.inserting.take()
        } else {
            self.inserting.clone()
        };
        let (mut objects, note) = match &inserting {
            Some(i) => (i.objects.clone(), i.dts.clone()),
            None => match self.clipboards.current() {
                Some(c) => (c.objects.clone(), c.dts.clone()),
                None => Default::default(),
            },
        };
        // MD-025: a form's own elements keep their logic only on form pages; elsewhere they
        // become plain graphics.
        let form_page = self
            .session()
            .and_then(|s| s.doc.get(page))
            .is_some_and(|p| !p.text(seized_core::form_page::FORM_KEY).is_empty());
        if !form_page {
            objects = objects
                .iter()
                .filter_map(seized_core::form_page::as_plain)
                .collect();
        }
        // MAC-013: a macro "to page scale" keeps its apparent size on this page's scale.
        let factor = inserting
            .as_ref()
            .and_then(|i| i.source_scale)
            .and_then(|from| {
                let to = self
                    .session()?
                    .doc
                    .get(page)
                    .map(|p| seized_core::page::PageRef(p).scale())?;
                ((to - from).abs() > 1e-9 && from > 0.0).then_some(to / from)
            });
        let t = match (factor, inserting.as_ref()) {
            (Some(k), Some(i)) => Transform::scale(k, i.handle).then(t),
            _ => t,
        };
        let layers =
            seized_core::layers::Layers::of(&self.session().ok_or("no project is open")?.doc);
        // ADR-0088: the properties a part's parts data fill, left alone by the value set.
        let mut parts_written: Vec<(ObjectId, String, u16)> = Vec::new();
        let (mut ids, mut changes, mut copied) = self.copies(&objects, &note, page, |o| {
            let props = if factor.is_some() {
                seized_core::text::transform_props(o, layers.of_element(o), &t)
            } else {
                Vec::new()
            };
            Some((graphics::shape_of(o)?.transform(&t), props))
        })?;
        // PRE-029, PRE-054: where the segments going along go, asked on P&I pages.
        if let Some(s) = copied.structures.first() {
            let stands = inserting.as_ref().and_then(|i| i.structure);
            let to = self.proposed_structure(page, &s.objects, &changes, stands)?;
            if self.asks_structure(page, &s.objects, &to) {
                let resume = crate::structure_sort_ui::Resume::Paste { page, offset };
                let d = crate::structure_sort_ui::StructureSort::new(resume, s.objects.clone(), to);
                self.structure_sort = Some(d);
                if drawing {
                    self.inserting = inserting;
                }
                return Ok(());
            }
            if stands.is_some() && self.sorting.is_none() {
                self.sorting = Some(Sorting::Chosen { to, number: true });
            }
        }
        let mut system = Vec::new();
        let label = match inserting.as_ref().map(|i| &i.kind) {
            Some(crate::macro_ui::InsertKind::Drawing) => "Insert drawing",
            Some(crate::macro_ui::InsertKind::Macro { name, letter, file }) => {
                // MAC-002…004: the macro's boxes kept or dropped, referencing, and the
                // protected groups they ask for.
                let dropped = seized_core::macro_box::apply_on_insertion(
                    &mut changes,
                    page,
                    seized_core::macro_box::is_macro_project(&self.settings),
                    self.settings
                        .bool(seized_core::macro_box::INSERT_BOXES_SETTING),
                    self.settings
                        .bool(seized_core::macro_box::INSERT_REFERENCING_SETTING),
                    inserting.as_ref().map_or("", |i| i.source_project.as_str()),
                );
                ids.retain(|id| !dropped.contains(id));
                // MAC-010: each copy knows the macro object it came from (its Macro ID).
                seized_core::macros::mark_objects(&mut changes, &copied.map);
                // ADR-0086: the inserted objects know the insertion they came from and
                // where its handle went.
                let handle = inserting.as_ref().map_or(offset, |i| i.handle + offset);
                // PART-014: a part's macro gives its main function the part.
                if let Some((number, variant)) = inserting.as_ref().and_then(|i| i.part.clone()) {
                    changes.extend(self.part_for_macro(&changes, &number, &variant)?);
                    // MAC-014: the macro's parts data assignment, last, so it wins.
                    if let Some(i) = inserting.as_ref().filter(|i| !i.parts_data.is_empty()) {
                        let central = &self
                            .parts
                            .as_ref()
                            .ok_or("no parts database is open")?
                            .session
                            .doc;
                        let part = seized_core::parts::find(central, &number, &variant)
                            .ok_or_else(|| format!("Part {number} is not in the parts database"))?;
                        parts_written = i.parts_data.remapped(&copied.map).apply(
                            part,
                            &mut changes,
                            seized_core::props::PropertyRegistry::shared(),
                        )?;
                    }
                }
                seized_core::macros::mark_inserted(
                    &mut changes,
                    name,
                    &file.display().to_string(),
                    *letter,
                    &ObjectId::new().to_string(),
                    handle,
                    self.settings
                        .bool(seized_core::macro_box::NESTED_BOXES_SETTING),
                );
                if let Some(seg) = inserting.as_ref().and_then(|i| i.segment) {
                    seized_core::planning_place::mark(&mut changes, seg);
                }
                // FUN-026: what the part's macro holds in its other variants, unplaced.
                if let Some((number, variant)) = inserting.as_ref().and_then(|i| i.part.clone())
                    && let Some((main, others)) =
                        self.other_variant_functions(&changes, (&number, &variant), file, *letter)?
                {
                    copied
                        .follow
                        .push((main, others.iter().map(|o| o.id).collect()));
                    changes.extend(others.into_iter().map(Change::Insert));
                }
                if inserting.as_ref().is_some_and(|i| !i.targets.is_empty()) {
                    system = self.place_targets(page, &mut changes, &mut ids, &mut copied)?;
                    "Place function"
                } else {
                    "Insert macro"
                }
            }
            None => "Paste elements",
        };
        let label = self.i18n.tr(label).to_string();
        // MAC-024: the placeholders inserted, for the value set dialog after the step.
        let mut placeholders: Vec<ObjectId> = changes
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o)
                    if seized_core::placeholder::is(o)
                        && !seized_core::placeholder::Data::of(o).sets.is_empty() =>
                {
                    Some(o.id)
                }
                _ => None,
            })
            .collect();
        // ADR-0104: a paste of a smart connect cut continues its cut connections.
        if inserting.is_none() {
            changes.extend(self.smart_paste(page, &changes, &copied)?);
        }
        let mark = self.session().map_or(0, |s| s.history.mark());
        self.commit_copies_on_page(page, label.clone(), changes, system, copied)?;
        self.element_selection.page = Some(page);
        self.element_selection.ids = ids.iter().copied().collect();
        // PRE-025: the macro of a planning object takes over its data, in the same step.
        if let Some(seg) = inserting.as_ref().and_then(|i| i.segment) {
            let filled = self.adopt_segment_macro(seg, &ids);
            if let Some(p) = self.project.as_mut() {
                p.session.history.squash_since(mark, &label);
            }
            let filled = filled?;
            placeholders.retain(|p| !filled.contains(p));
        }
        if !drawing
            && !placeholders.is_empty()
            && self
                .settings
                .bool(seized_core::macro_box::VALUE_SETS_WINDOW_SETTING)
        {
            self.ask_assign_value_set(placeholders)?;
            if let Some(Dialog::AssignValueSet(d)) = self.dialog.as_mut() {
                d.skip = parts_written;
            }
        }
        // FUN-028: placing existing functions ends with the last one.
        if self.inserting.as_ref().is_some_and(|i| {
            i.targets.is_empty() && inserting.as_ref().is_some_and(|j| !j.targets.is_empty())
        }) {
            self.inserting = None;
            self.tools.cancel();
            return Ok(());
        }
        // PART-037: a part of several fluid trades asks which one applies.
        if let Some((number, variant)) = inserting.as_ref().and_then(|i| i.part.clone()) {
            let main = self.session().and_then(|s| {
                self.element_selection
                    .ids
                    .iter()
                    .filter_map(|id| s.doc.get(*id))
                    .find(|o| {
                        o.class == seized_core::function::CLASS
                            && seized_core::function::Function(o).is_main()
                    })
                    .map(|o| o.id)
            });
            if let Some(main) = main {
                self.ask_trade_for_part(main, &number, &variant);
            }
        }
        if inserting.is_some() && !drawing {
            self.macro_placed(offset);
        }
        Ok(())
    }

    /// Pairs the inserted macro copies in `changes` with the functions still to place
    /// (FUN-028), on `page`: with a template group, its unplaced members join on multi-line
    /// and fluid power pages. The paired functions leave the ones still to place; their
    /// changes are the app's (placement and symbol data are read-only to users), returned
    /// for the system part of the step. The copies taken over or dropped are neither
    /// selected nor renumbered, nor are those that joined a placed device.
    fn place_targets(
        &mut self,
        page: ObjectId,
        changes: &mut Vec<Change>,
        ids: &mut [ObjectId],
        copied: &mut Copied,
    ) -> Result<Vec<Change>, String> {
        let targets = self
            .inserting
            .as_ref()
            .map(|i| i.targets.clone())
            .unwrap_or_default();
        let completion = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let grouped = doc.get(page).is_some_and(|p| {
            matches!(
                seized_core::page::PageRef(p).page_type(),
                seized_core::PageType::SchematicMultiLine | seized_core::PageType::FluidSchematic
            )
        });
        let targets = if grouped {
            seized_core::macro_placement::with_template_groups(doc, &targets, &completion)
        } else {
            targets
        };
        // FUN-021: an unplaced device group is placed as a whole.
        let targets = seized_core::groups::with_device_groups(doc, &targets);
        // DEV-061: with the user setting on, the designations must match as well.
        let strict = self
            .settings
            .bool(seized_core::function::CONSIDER_DESIGNATIONS_SETTING);
        let paired =
            seized_core::macro_placement::pair(doc, changes, &targets, &completion, strict);
        if paired.placed.is_empty() {
            return Err("The macro holds no function of the functions' definitions".into());
        }
        let placed: Vec<ObjectId> = paired.placed.iter().map(|(_, t)| *t).collect();
        let (system, user): (Vec<Change>, Vec<Change>) = std::mem::take(changes)
            .into_iter()
            .partition(|c| placed.contains(&c.target()));
        *changes = user;
        let gone = |id: &ObjectId| {
            paired.placed.iter().any(|(c, _)| c == id)
                || paired.joined.contains(id)
                || paired.dropped.contains(id)
        };
        for id in ids.iter_mut() {
            if let Some((_, t)) = paired.placed.iter().find(|(c, _)| c == id) {
                *id = *t;
            }
        }
        copied.functions.retain(|id| !gone(id));
        copied.follow.retain(|(main, _)| !gone(main));
        for (_, aux) in &mut copied.follow {
            aux.retain(|id| !gone(id));
        }
        copied.note.empty.retain(|(id, _)| !gone(id));
        copied.note.own.retain(|o| !gone(&o.id));
        // What the macro cannot place leaves too: no function of its definition.
        let Some(i) = self.inserting.as_ref() else {
            return Ok(system);
        };
        let definitions: Vec<&str> = i
            .objects
            .iter()
            .filter(|o| o.class == seized_core::function::CLASS)
            .map(|o| seized_core::function::Function(o).definition_key())
            .collect();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let left: Vec<ObjectId> = i
            .targets
            .iter()
            .copied()
            .filter(|t| {
                !placed.contains(t)
                    && doc.get(*t).is_some_and(|o| {
                        definitions.contains(&seized_core::function::Function(o).definition_key())
                    })
            })
            .collect();
        if let Some(i) = self.inserting.as_mut() {
            i.targets = left;
        }
        Ok(system)
    }

    /// The changes giving the functions among inserted `changes` part `number`/`variant` of
    /// the central database and, for an assembly or module, its positions
    /// ([`seized_core::part_structure::macro_parts`]: PART-014, PART-023, PART-024); the
    /// project's parts store takes copies of them all.
    fn part_for_macro(
        &self,
        changes: &[Change],
        number: &str,
        variant: &str,
    ) -> Result<Vec<Change>, String> {
        use seized_core::part_reference::{self as pr, Row};
        let functions: Vec<&Object> = changes
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o) if o.class == seized_core::function::CLASS => Some(o),
                _ => None,
            })
            .collect();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let central = &self
            .parts
            .as_ref()
            .ok_or("no parts database is open")?
            .session
            .doc;
        let part = seized_core::parts::find(central, number, variant)
            .ok_or_else(|| format!("Part {number} is not in the parts database"))?;
        let given = seized_core::part_structure::macro_parts(central, part, &functions);
        let wanted: Vec<(String, String)> = given
            .iter()
            .flat_map(|(_, rows)| rows.iter().map(|(n, v, _)| (n.clone(), v.clone())))
            .collect();
        let mut out = pr::store_parts(doc, central, &wanted)?;
        for (f, rows) in given {
            let rows: Vec<Row> = rows
                .iter()
                .map(|(n, v, q)| {
                    let mut r = Row::new(n, v);
                    r.count = *q;
                    r
                })
                .collect();
            out.extend(pr::new_references(f, &rows)?);
        }
        Ok(out)
    }

    fn ask_insertion_mode(&mut self, copy: Copying) {
        let online = self.completion().online;
        self.dialog = Some(Dialog::InsertionMode {
            copy,
            mode: seized_core::numbering::CopyMode::Number,
            number_prefix: online.number_prefix,
            number_circuit: online.fluid_number_circuit,
            always: false,
        });
    }

    /// Duplicates the selection as `copy` says (NUM-027): in the project's insertion mode,
    /// not the last paste's; "with prompt" asks first when devices are among the elements.
    pub(crate) fn duplicate(&mut self, copy: Copying) -> Result<(), String> {
        self.paste_mode = None;
        if self.completion().online.copy_mode == seized_core::numbering::CopyMode::Prompt
            && self.copies_devices(&copy)
        {
            self.ask_insertion_mode(copy);
            return Ok(());
        }
        self.make_copy(copy)
    }

    /// Whether `copy` has something to number.
    fn copies_devices(&self, copy: &Copying) -> bool {
        use seized_core::layout_space::is_numbered;
        match copy {
            Copying::Paste { page, .. }
            | Copying::Duplicate { page, .. }
            | Copying::Transformed { page, .. } => self
                .selected_elements(*page)
                .iter()
                .any(|o| o.class == seized_core::function::CLASS),
            Copying::Items(items) => self.session().is_some_and(|s| {
                let mut all = items
                    .ids
                    .iter()
                    .flat_map(|id| s.doc.copy_subtree(*id, None));
                all.any(|o| is_numbered(&o))
            }),
            Copying::LayoutSpaces(_) => self
                .layout_clipboard
                .as_ref()
                .is_some_and(|c| c.copies.iter().any(|c| c.objects.iter().any(is_numbered))),
            Copying::Macro3d { .. } => {
                let m = self.tools3d.macro_in_hand.as_ref();
                m.is_some_and(|m| m.body.body.elements.iter().any(is_numbered))
            }
        }
    }

    /// How the copies being made are numbered: as chosen for them, else as the project says.
    pub(crate) fn copy_mode(&self) -> seized_core::numbering::CopyMode {
        use seized_core::numbering::CopyMode;
        self.paste_mode
            .unwrap_or_else(|| match self.completion().online.copy_mode {
                CopyMode::Prompt => CopyMode::Number,
                mode => mode,
            })
    }

    /// Makes `copy`, numbered in the mode chosen.
    pub(crate) fn make_copy(&mut self, copy: Copying) -> Result<(), String> {
        let done = match copy {
            // Further clicks of the paste reuse the mode.
            Copying::Paste { page, offset } => return self.place_clipboard(page, offset),
            Copying::Duplicate {
                page,
                offset,
                total,
            } => self.duplicate_elements(page, offset, total),
            Copying::Transformed { page, by } => self.transform_elements(page, &by, true),
            Copying::Items(items) => self.copy_items_3d(&items),
            Copying::LayoutSpaces(d) => self.paste_layout_spaces(&d).map(|_| ()),
            Copying::Macro3d { surface, frame } => {
                self.insert_3d_macro(surface, &frame).map(|_| ())
            }
        };
        self.paste_mode = None;
        done
    }

    /// The insertion mode chosen in its dialog (NUM-028): for this paste, and with "always use"
    /// as the project's mode, so the dialog no longer asks; prefix numbering as chosen.
    pub fn choose_insertion_mode(
        &mut self,
        mode: seized_core::numbering::CopyMode,
        number_prefix: bool,
        number_circuit: bool,
        always: bool,
    ) -> Result<(), String> {
        use seized_core::numbering as n;
        self.paste_mode = Some(mode);
        if number_prefix != self.settings.bool(n::NUMBER_PREFIX_SETTING) {
            self.set_setting(n::NUMBER_PREFIX_SETTING, Value::Bool(number_prefix))?;
        }
        // FLU-019: "Number circuit number if existing" for fluid devices.
        let circuit = seized_core::fluid_tag::NUMBER_CIRCUIT_SETTING;
        if number_circuit != self.settings.bool(circuit) {
            self.set_setting(circuit, Value::Bool(number_circuit))?;
        }
        if always {
            let key = match mode {
                n::CopyMode::Keep => "keep",
                n::CopyMode::Number => "number",
                n::CopyMode::Flag => "flag",
                n::CopyMode::Prompt => "prompt",
            };
            self.set_setting(n::COPY_MODE_SETTING, Value::Text(key.into()))?;
        }
        Ok(())
    }

    /// Grid (HDOC-021): the dialog for the selected rectangles' rows and columns.
    pub(crate) fn ask_grid(&mut self, page: ObjectId) {
        self.dialog = Some(Dialog::EditElements(EditDialog {
            page,
            kind: EditAsk::Grid {
                rows: 2,
                columns: 2,
            },
        }));
    }

    /// Grid (HDOC-021): each selected rectangle gets the lines dividing it into `rows` by
    /// `columns` equal cells; the rectangle stays as the grid's outline.
    pub fn grid_elements(&mut self, page: ObjectId, rows: u32, columns: u32) -> Result<(), String> {
        let mut changes = Vec::new();
        for o in self.selected_elements(page) {
            if let Some(r) = seized_core::graphics::shape_of(&o) {
                for line in grid_lines(r, rows, columns) {
                    changes.push(seized_core::graphics::new_element(page, line).1);
                }
            }
        }
        if changes.is_empty() {
            return Err(self.i18n.tr("Select the rectangles to divide").to_string());
        }
        let label = self.i18n.tr("Grid").to_string();
        self.commit_on_page(page, label, changes)
    }

    pub(crate) fn ask_scale(&mut self, page: ObjectId, origin: Point) {
        self.dialog = Some(Dialog::EditElements(EditDialog {
            page,
            kind: EditAsk::Scale {
                origin,
                factor: 1.0,
            },
        }));
    }

    pub(crate) fn ask_duplicate(&mut self, page: ObjectId, offset: Point) {
        self.dialog = Some(Dialog::EditElements(EditDialog {
            page,
            kind: EditAsk::Duplicate { offset, total: 2 },
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use seized_core::PageType;
    use seized_geom::pt;

    fn add_page(s: &mut AppState, name: &str) -> ObjectId {
        s.create_page(name, PageType::SchematicMultiLine, "", "", "")
            .unwrap()
    }

    /// A project with one page; the folder lives as long as the state.
    fn state_with_page() -> (tempfile::TempDir, Checked, ObjectId) {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = add_page(&mut s, "1");
        (tmp, s, page)
    }

    fn page_shapes(s: &mut AppState, page: ObjectId) -> Vec<Shape> {
        s.page_content(page)
            .map(|c| c.items.iter().map(|it| it.shape.clone()).collect())
            .unwrap_or_default()
    }

    #[test]
    fn duplicating_with_five_in_all_adds_four_equally_spaced_copies() {
        // GED-024 acceptance.
        let (_tmp, mut s, page) = state_with_page();
        s.start_tool(Tool::Rectangle {
            first: None,
            from_center: false,
        });
        s.pick_point(page, pt(10.0, 10.0), false).unwrap();
        s.pick_point(page, pt(20.0, 15.0), false).unwrap();
        s.select_all_elements(page);
        s.start_tool(Tool::Duplicate { base: None });
        s.pick_point(page, pt(10.0, 10.0), false).unwrap();
        s.pick_point(page, pt(30.0, 10.0), false).unwrap();
        let Some(Dialog::EditElements(mut d)) = s.dialog.take() else {
            panic!("asks the count")
        };
        let EditAsk::Duplicate { total, .. } = &mut d.kind else {
            panic!()
        };
        *total = 5;
        let EditAsk::Duplicate { offset, total } = d.kind else {
            unreachable!()
        };
        s.duplicate_elements(page, offset, total).unwrap();
        let mut xs: Vec<f64> = page_shapes(&mut s, page)
            .iter()
            .map(|r| r.bounds().min.x)
            .collect();
        xs.sort_by(f64::total_cmp);
        assert_eq!(xs, [10.0, 30.0, 50.0, 70.0, 90.0]);
        assert_eq!(s.element_selection.ids.len(), 4, "the copies are selected");
        s.project.as_mut().unwrap().session.undo().unwrap();
        assert_eq!(page_shapes(&mut s, page).len(), 1, "one step");
    }

    #[test]
    fn scaling_a_rectangle_by_two_about_a_corner_doubles_it() {
        // GED-029 acceptance.
        let (_tmp, mut s, page) = state_with_page();
        s.start_tool(Tool::Rectangle {
            first: None,
            from_center: false,
        });
        s.pick_point(page, pt(10.0, 10.0), false).unwrap();
        s.pick_point(page, pt(30.0, 20.0), false).unwrap();
        s.select_all_elements(page);
        s.transform_elements(page, &Transform::scale(2.0, pt(10.0, 10.0)), false)
            .unwrap();
        let b = page_shapes(&mut s, page)[0].bounds();
        assert_eq!((b.min, b.width(), b.height()), (pt(10.0, 10.0), 40.0, 20.0));
    }

    #[test]
    fn ctrl_rotates_a_copy_and_delete_removes_the_selection() {
        let (_tmp, mut s, page) = state_with_page();
        s.start_tool(Tool::Line { start: None });
        s.pick_point(page, pt(10.0, 10.0), false).unwrap();
        s.pick_point(page, pt(20.0, 10.0), false).unwrap();
        s.tools.cancel();
        s.select_all_elements(page);
        s.start_tool(Tool::Rotate { pivot: None });
        s.pick_point(page, pt(10.0, 10.0), false).unwrap();
        s.pick_point(page, pt(10.0, 30.0), true).unwrap();
        let shapes = page_shapes(&mut s, page);
        assert_eq!(shapes.len(), 2, "the original stays");
        let Shape::Line { b, .. } = shapes[1] else {
            panic!()
        };
        assert!(b.approx_eq(pt(10.0, 20.0)), "rotated by 90°");
        assert_eq!(s.element_selection.ids.len(), 1, "the copy is selected");
        s.delete_elements().unwrap();
        assert_eq!(page_shapes(&mut s, page).len(), 1);
        assert!(s.element_selection.is_empty());
    }

    #[test]
    fn stretching_moves_the_corner_in_the_window() {
        let (_tmp, mut s, page) = state_with_page();
        s.start_tool(Tool::Rectangle {
            first: None,
            from_center: false,
        });
        s.pick_point(page, pt(0.0, 0.0), false).unwrap();
        s.pick_point(page, pt(10.0, 10.0), false).unwrap();
        s.start_tool(Tool::Stretch {
            corner: None,
            window: None,
            base: None,
        });
        for p in [pt(5.0, -1.0), pt(12.0, 12.0), pt(10.0, 0.0), pt(15.0, 0.0)] {
            s.pick_point(page, p, false).unwrap();
        }
        let b = page_shapes(&mut s, page)[0].bounds();
        assert_eq!((b.width(), b.height()), (15.0, 10.0));
    }

    #[test]
    fn cut_and_paste_on_another_page_keep_the_properties() {
        let (_tmp, mut s, page) = state_with_page();
        s.start_tool(Tool::Line { start: None });
        s.pick_point(page, pt(0.0, 0.0), false).unwrap();
        s.pick_point(page, pt(10.0, 0.0), false).unwrap();
        s.tools.cancel();
        s.select_all_elements(page);
        let id = s.element_selection.ids[0];
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "thick",
                vec![Change::set(
                    id,
                    graphics::LINE_THICKNESS_KEY,
                    seized_core::value::Value::Coord(0.5),
                )],
            )
            .unwrap();
        s.copy_elements(true).unwrap();
        assert!(page_shapes(&mut s, page).is_empty(), "cut");
        let other = add_page(&mut s, "2");
        s.paste_elements().unwrap();
        s.pick_point(other, pt(0.0, 50.0), false).unwrap();
        assert_eq!(s.tools.active, Tool::Idle, "a paste ends");
        let doc = &s.session().unwrap().doc;
        let pasted = graphics::elements(doc, other);
        assert_eq!(pasted.len(), 1);
        assert_ne!(pasted[0].id, id, "a new object");
        assert_eq!(
            pasted[0].get(graphics::LINE_THICKNESS_KEY),
            Some(&seized_core::value::Value::Coord(0.5))
        );
        assert_eq!(
            graphics::shape_of(pasted[0]),
            Some(&Shape::Line {
                a: pt(0.0, 50.0),
                b: pt(10.0, 50.0)
            })
        );
    }

    #[test]
    fn several_clipboards_without_a_description_and_one_deleted() {
        // MAC-025: "Do not show description dialog" keeps each copy without asking; the
        // paste chooser's delete removes one.
        let (_tmp, mut s, page) = state_with_page();
        let (_, line) = graphics::new_element(
            page,
            Shape::Line {
                a: pt(0.0, 0.0),
                b: pt(10.0, 0.0),
            },
        );
        let Change::Insert(l) = &line else { panic!() };
        let id = l.id;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("l", vec![line])
            .unwrap();
        for k in [
            crate::clipboard::MULTIPLE_SETTING,
            crate::clipboard::NO_DESCRIPTION_SETTING,
        ] {
            s.set_setting(k, Value::Bool(true)).unwrap();
        }
        s.element_selection.page = Some(page);
        s.element_selection.ids = [id].into_iter().collect();
        s.copy_elements(false).unwrap();
        s.copy_elements(false).unwrap();
        assert!(s.dialog.is_none(), "no description asked");
        assert_eq!(s.clipboards.list().len(), 2);
        assert!(s.clipboards.list().iter().all(|c| c.at > 0), "dated");
        s.clipboards.remove(0);
        assert_eq!(s.clipboards.list().len(), 1);
    }

    #[test]
    fn a_pasted_device_is_numbered_as_the_insertion_mode_says() {
        // NUM-027 acceptance: copy K1, paste with "number": the copy is K2. NUM-028: with
        // "prompt" the insertion mode dialog asks; "do not modify" keeps K1, and "always use"
        // makes it the project's mode so the dialog asks no more.
        use seized_core::identifier::Block;
        use seized_core::numbering::{self as n, CopyMode};
        let (_tmp, mut s, page) = state_with_page();
        let coil = s
            .place_symbol(
                page,
                pt(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let dt = |s: &AppState, id: ObjectId| {
            s.session()
                .unwrap()
                .doc
                .get(id)
                .unwrap()
                .text(Block::Device.key())
                .to_string()
        };
        assert_eq!(dt(&s, coil), "K1");
        s.element_selection.page = Some(page);
        s.element_selection.ids = [coil].into_iter().collect();
        s.store_clip(false, String::new()).unwrap();
        let pasted = |s: &AppState| -> ObjectId { *s.element_selection.ids.first().unwrap() };
        s.place_clipboard(page, pt(0.0, -40.0)).unwrap();
        assert_eq!(dt(&s, pasted(&s)), "K2");
        s.set_setting(n::COPY_MODE_SETTING, Value::Text("prompt".into()))
            .unwrap();
        // NUM-027: the duplicate command asks too, each time.
        let copy = Copying::Duplicate {
            page,
            offset: pt(200.0, 0.0),
            total: 2,
        };
        s.element_selection.ids = [coil].into_iter().collect();
        s.duplicate(copy.clone()).unwrap();
        assert!(
            matches!(&s.dialog, Some(Dialog::InsertionMode { copy: c, .. }) if *c == copy),
            "asked before duplicating"
        );
        s.dialog = None;
        s.choose_insertion_mode(CopyMode::Flag, false, false, false)
            .unwrap();
        s.make_copy(copy).unwrap();
        assert_eq!(dt(&s, pasted(&s)), "?K3");
        assert_eq!(s.paste_mode, None, "the next one asks again");
        s.project.as_mut().unwrap().session.undo().unwrap();
        s.place_chosen_clip().unwrap();
        s.place_clipboard(page, pt(0.0, -80.0)).unwrap();
        assert!(
            matches!(s.dialog, Some(Dialog::InsertionMode { .. })),
            "asked"
        );
        s.dialog = None;
        s.choose_insertion_mode(CopyMode::Keep, false, false, true)
            .unwrap();
        s.place_clipboard(page, pt(0.0, -80.0)).unwrap();
        assert_eq!(dt(&s, pasted(&s)), "K1", "not modified");
        assert_eq!(s.settings.text(n::COPY_MODE_SETTING), "keep", "always used");
        // NUM-028: the second K1 is reported in the message log, in the paste's step.
        let reported = |s: &AppState| {
            seized_core::check::messages(&s.session().unwrap().doc)
                .iter()
                .filter(|m| m.number == 15001)
                .map(|m| m.object)
                .collect::<Vec<_>>()
        };
        assert_eq!(reported(&s), vec![Some(pasted(&s))]);
        s.project.as_mut().unwrap().session.undo().unwrap();
        assert!(reported(&s).is_empty(), "one undo takes paste and message");
    }

    #[test]
    fn smart_connect_ends_cut_lines_in_interruption_points_and_paste_continues_them() {
        // CON-037 acceptance: cutting a part with external lines leaves an interruption
        // point on the source page for each; pasting "do not modify" gives the part points
        // of the same names. CON-038: min digits 3 names them 001, 002.
        use seized_core::smart_connect as sc;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ty = seized_core::PageType::SchematicMultiLine;
        let source = s.create_page("1", ty, "", "", "").unwrap();
        let target = s.create_page("2", ty, "", "", "").unwrap();
        s.open_page(source);
        let coil = |s: &mut AppState, y: f64| {
            s.place_symbol(
                source,
                Point::new(100.0, y),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap()
        };
        let ids = [
            coil(&mut s, 200.0),
            coil(&mut s, 150.0),
            coil(&mut s, 100.0),
        ];
        let lines = |s: &AppState, page| {
            seized_core::connection::page_lines(&s.session().unwrap().doc, page).len()
        };
        assert_eq!(lines(&s, source), 2, "the coils in a column connect");
        s.set_setting(sc::SETTING, Value::Bool(true)).unwrap();
        let keys = sc::keys(seized_core::check::Trade::ElectricalEngineering);
        s.set_setting(keys.min_digits, Value::Int(3)).unwrap();
        s.element_selection.page = Some(source);
        s.element_selection.ids = [ids[1]].into_iter().collect();
        s.copy_elements(true).unwrap();
        let points = |s: &AppState, page| -> Vec<String> {
            let doc = &s.session().unwrap().doc;
            let mut v: Vec<String> = seized_core::interruption::all(doc)
                .filter(|o| o.parent == Some(page))
                .map(|o| {
                    o.text(seized_core::identifier::Block::Device.key())
                        .to_string()
                })
                .collect();
            v.sort();
            v
        };
        assert_eq!(points(&s, source), ["001", "002"]);
        assert_eq!(
            lines(&s, source),
            2,
            "each remaining coil ends in its point"
        );
        // Pasted "do not modify" on page 2: the same names at the cut points.
        s.paste_mode = Some(seized_core::numbering::CopyMode::Keep);
        s.place_clipboard(target, Point::new(0.0, 0.0)).unwrap();
        assert_eq!(points(&s, target), ["001", "002"]);
        assert_eq!(lines(&s, target), 2, "the pasted coil connects to both");
        // Used once: a second paste brings none.
        s.paste_mode = Some(seized_core::numbering::CopyMode::Keep);
        s.place_clipboard(target, Point::new(100.0, 0.0)).unwrap();
        assert_eq!(points(&s, target), ["001", "002"]);
    }

    #[test]
    fn smart_connect_takes_the_symbols_and_distances_of_the_trades_scheme() {
        // CON-038: symbol and distance by side and direction; a break point at the unused
        // connection point of a two-point symbol keeps autoconnect from going on there.
        use seized_core::connection_symbol as cs;
        use seized_core::smart_connect as sc;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ty = seized_core::PageType::SchematicMultiLine;
        let source = s.create_page("1", ty, "", "", "").unwrap();
        s.open_page(source);
        let ids: Vec<ObjectId> = [200.0, 150.0, 100.0]
            .into_iter()
            .map(|y| {
                s.place_symbol(
                    source,
                    Point::new(100.0, y),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap()
            })
            .collect();
        s.set_setting(sc::SETTING, Value::Bool(true)).unwrap();
        let keys = sc::keys(seized_core::check::Trade::ElectricalEngineering);
        s.set_setting(keys.scheme, Value::Text(sc::TWO_POINT_SCHEME.into()))
            .unwrap();
        s.element_selection.page = Some(source);
        s.element_selection.ids = [ids[1]].into_iter().collect();
        s.copy_elements(true).unwrap();
        let doc = &s.session().unwrap().doc;
        let points: Vec<_> = seized_core::interruption::all(doc).collect();
        assert_eq!(points.len(), 2);
        assert!(points.iter().all(|o| {
            seized_core::component::SymbolRef::of(o).unwrap().number
                == cs::INTERRUPTION_POINT_THROUGH
        }));
        assert_eq!(cs::break_points(doc, source).len(), 2);
        assert_eq!(
            seized_core::connection::page_lines(doc, source).len(),
            2,
            "each coil to its point, and the free ends to nothing"
        );
        s.project.as_mut().unwrap().session.undo().unwrap();
        assert_eq!(
            seized_core::interruption::all(&s.session().unwrap().doc).count(),
            0,
            "one step"
        );
    }

    #[test]
    fn a_rectangle_divides_into_a_grid_of_lines() {
        // T10.63: 3 rows and 2 columns of a 20 × 30 rectangle: two lines across, one up.
        let r = Shape::Rectangle {
            corner: pt(0.0, 0.0),
            width: 20.0,
            height: 30.0,
            angle: 0.0,
        };
        let lines = grid_lines(&r, 3, 2);
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines[0],
            Shape::Line {
                a: pt(0.0, 10.0),
                b: pt(20.0, 10.0)
            }
        );
        assert_eq!(
            lines[2],
            Shape::Line {
                a: pt(10.0, 0.0),
                b: pt(10.0, 30.0)
            }
        );
        assert!(grid_lines(&Shape::Point { at: pt(0.0, 0.0) }, 3, 3).is_empty());
    }
}
