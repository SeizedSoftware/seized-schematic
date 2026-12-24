//! Select structure (T14.22, ADR-0279; spec PRE-029, PRE-054, PRE-056): where the segments
//! coming along with copies and macros go in the project's structure, asked before they are
//! placed on a P&I page.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use eframe::egui;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::segment_carry as carry;
use seized_core::segment_tree::Destination;
use seized_core::segments::{self as sg, Basic};
use seized_core::value::Value;
use seized_geom::Point;

use crate::element_edit::Sorting;
use crate::i18n::I18n;
use crate::state::AppState;

/// What goes on once the structure is chosen.
#[derive(Debug, Clone, PartialEq)]
pub enum Resume {
    /// Placing the clipboard or the macro on the cursor.
    Paste { page: ObjectId, offset: Point },
    /// Exchanging a placed macro for a variant (PRE-054).
    Exchange {
        element: ObjectId,
        path: PathBuf,
        letter: char,
        options: seized_core::macros::UpdateOptions,
    },
}

/// The Select structure window.
#[derive(Debug, Clone, PartialEq)]
pub struct StructureSort {
    pub resume: Resume,
    /// What is copied: its segments are the source.
    pub objects: Vec<Object>,
    /// Where each sorted segment goes; what is below one goes with it.
    pub to: BTreeMap<ObjectId, Destination>,
    /// Device tags and designations already taken are numbered on.
    pub number: bool,
    /// The source as a list, not as its tree.
    pub list: bool,
    pub source: BTreeSet<ObjectId>,
    pub target: Option<ObjectId>,
    pub error: Option<String>,
}

impl StructureSort {
    pub fn new(
        resume: Resume,
        objects: Vec<Object>,
        to: BTreeMap<ObjectId, Destination>,
    ) -> StructureSort {
        StructureSort {
            resume,
            objects,
            to,
            number: true,
            list: false,
            source: BTreeSet::new(),
            target: None,
            error: None,
        }
    }

    fn get(&self, id: ObjectId) -> Option<&Object> {
        self.objects
            .iter()
            .find(|o| o.id == id && o.class == sg::CLASS)
    }

    fn below(&self, id: ObjectId) -> impl Iterator<Item = &Object> {
        self.objects
            .iter()
            .filter(move |o| o.class == sg::CLASS && o.parent == Some(id))
    }

    /// The segments above `id`, the closest first.
    fn above(&self, id: ObjectId) -> Vec<ObjectId> {
        let mut out = Vec::new();
        let mut at = self.get(id).and_then(|o| o.parent);
        while let Some(o) = at.and_then(|p| self.get(p)) {
            out.push(o.id);
            at = o.parent;
        }
        out
    }

    /// Segment `id` and all below it.
    fn branch(&self, id: ObjectId) -> Vec<ObjectId> {
        let mut out = vec![id];
        let mut k = 0;
        while k < out.len() {
            let more: Vec<ObjectId> = self.below(out[k]).map(|o| o.id).collect();
            out.extend(more);
            k += 1;
        }
        out
    }

    /// The segments drawn here that have no place in the project yet.
    pub fn unsorted(&self) -> Vec<&Object> {
        carry::named(&self.objects)
            .into_iter()
            .filter(|id| !carry::is_sorted(&self.objects, &self.to, *id))
            .filter_map(|id| self.get(id))
            .collect()
    }

    /// Selects source segment `id`, with `add` beside the others.
    pub fn select(&mut self, id: ObjectId, add: bool) {
        if !add {
            self.source.clear();
        }
        if !self.source.remove(&id) {
            self.source.insert(id);
        }
    }

    /// The selected source segments, refused when one lies below another.
    fn chosen(&self) -> Result<Vec<ObjectId>, String> {
        if self.source.is_empty() {
            return Err("Select segments of the source".into());
        }
        if self
            .source
            .iter()
            .any(|id| self.above(*id).iter().any(|a| self.source.contains(a)))
        {
            return Err("Do not select a segment together with one below it".into());
        }
        Ok(self.source.iter().copied().collect())
    }

    /// Insert: the selected source segments, with everything below them, below the selected
    /// segment of the project.
    pub fn insert(&mut self, doc: &Document) -> Result<(), String> {
        let ids = self.chosen()?;
        let target = self.target.ok_or("Select a segment of the project")?;
        for id in &ids {
            let definition = self.get(*id).map_or("", |o| o.text(sg::DEFINITION_KEY));
            if sg::definition(doc, definition).is_some()
                && let Some(e) = sg::place_problem(doc, target, definition)
            {
                return Err(e);
            }
        }
        for id in ids {
            for x in self.branch(id) {
                self.to.remove(&x);
            }
            self.to.insert(id, Destination::Below(target));
        }
        Ok(())
    }

    /// Assign: the selected segment of the project takes the place of the selected source
    /// segment, their equal substructures too; assigned already, the assignment is taken
    /// back.
    pub fn assign(&mut self, doc: &Document) -> Result<(), String> {
        let ids = self.chosen()?;
        if ids.iter().all(|id| self.is_assigned(*id)) {
            return self.undo();
        }
        let [id] = ids[..] else {
            return Err("Select one segment of the source to assign".into());
        };
        let target = self
            .target
            .and_then(|t| doc.get(t))
            .filter(|t| t.class == sg::CLASS)
            .ok_or("Select a segment of the project")?;
        let o = self.get(id).ok_or("No such segment")?;
        if carry::basic_among(doc, &self.objects, o) != sg::basic_of(doc, target) {
            return Err("Assign a segment to one of the same basic definition".into());
        }
        let taken = self
            .to
            .iter()
            .any(|(k, d)| *k != id && *d == Destination::Same(target.id));
        if taken {
            return Err("Another segment is assigned to this one".into());
        }
        let matching = carry::matching(doc, &self.objects, id, target.id);
        for x in self.branch(id) {
            self.to.remove(&x);
        }
        self.to.extend(matching);
        Ok(())
    }

    /// Undo: the selected segments go back to the source, with the structure they went with.
    pub fn undo(&mut self) -> Result<(), String> {
        for id in self.chosen()? {
            let top = std::iter::once(id)
                .chain(self.above(id))
                .rfind(|x| self.to.contains_key(x));
            if let Some(top) = top {
                for x in self.branch(top) {
                    self.to.remove(&x);
                }
            }
        }
        Ok(())
    }

    pub fn is_assigned(&self, id: ObjectId) -> bool {
        matches!(self.to.get(&id), Some(Destination::Same(_)))
    }
}

/// A row of the project's structure.
struct Row {
    /// None: the project itself.
    id: ObjectId,
    depth: usize,
    text: String,
    /// Coming from the source.
    new: bool,
    assigned: bool,
}

fn name(o: &Object, titles: &BTreeMap<String, String>) -> String {
    let designation = o.text(sg::DESIGNATION_KEY);
    let title = titles
        .get(o.text(sg::DEFINITION_KEY))
        .map_or(o.text(sg::DEFINITION_KEY), String::as_str);
    if designation.is_empty() {
        title.to_string()
    } else {
        format!("{designation} ({title})")
    }
}

impl AppState {
    /// The project's structure segments to choose from, the empty choice first (PRE-043).
    pub(crate) fn structure_segment_choices(&self) -> Vec<(Value, String)> {
        let mut v: Vec<(Value, String)> = self.session().map_or_else(Vec::new, |s| {
            s.doc
                .of_class(sg::CLASS)
                .filter(|o| sg::basic_of(&s.doc, o) == Some(Basic::StructureSegment))
                .map(|o| {
                    let text = sg::full_designation(&s.doc, o);
                    (seized_core::segment_graphics::end_value(o.id), text)
                })
                .collect()
        });
        v.sort_by(|a, b| a.1.cmp(&b.1));
        v.insert(0, (Value::Text(String::new()), "-".into()));
        v
    }

    /// Whether the segments of `objects`, sorted as `to` proposes, are asked about before
    /// they are placed on `page`: on P&I pages, when segments are made or have no place, and
    /// the page's structure segment does not say where they go (PRE-043, PRE-054).
    pub(crate) fn asks_structure(
        &self,
        page: ObjectId,
        objects: &[Object],
        to: &BTreeMap<ObjectId, Destination>,
    ) -> bool {
        let drawn = carry::named(objects);
        let made = |id: &ObjectId| !matches!(to.get(id), Some(Destination::Same(_)));
        let placed = drawn.iter().all(|id| carry::is_sorted(objects, to, *id));
        let page_says = self
            .session()
            .is_some_and(|s| seized_core::segment_graphics::page_segment(&s.doc, page).is_some());
        self.sorting.is_none()
            && self.is_pid_page(page)
            && objects
                .iter()
                .any(|o| o.class == sg::CLASS && drawn.contains(&o.id) && made(&o.id))
            && !(page_says && placed)
    }

    /// OK in the Select structure window: goes on with what asked.
    pub fn sort_structure(&mut self, d: &StructureSort) -> Result<(), String> {
        let unsorted = d.unsorted();
        if let Some(o) = unsorted.first() {
            return Err(format!(
                "{} {}",
                self.i18n
                    .tr("Insert or assign every placed segment first. Missing:"),
                o.text(sg::DESIGNATION_KEY)
            ));
        }
        self.sorting = Some(Sorting::Chosen {
            to: d.to.clone(),
            number: d.number,
        });
        let result = match &d.resume {
            Resume::Paste { page, offset } => self.place_clipboard(*page, *offset),
            Resume::Exchange {
                element,
                path,
                letter,
                options,
            } => {
                let r = self.exchange_placed_macro(*element, path, *letter, *options);
                self.sorting = None;
                r
            }
        };
        if result.is_err() {
            self.sorting = None;
        }
        result
    }

    fn definition_titles(&self) -> BTreeMap<String, String> {
        self.session()
            .map(|s| {
                sg::definitions(&s.doc)
                    .into_iter()
                    .map(|d| d.text(sg::NAME_KEY).to_string())
                    .map(|n| (n.clone(), self.definition_title(&n)))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The project's structure as it will be.
    fn structure_rows(&self, d: &StructureSort, titles: &BTreeMap<String, String>) -> Vec<Row> {
        let Some(p) = self.project.as_ref() else {
            return Vec::new();
        };
        let doc = &p.session.doc;
        let assigned: BTreeSet<ObjectId> =
            d.to.values()
                .filter_map(|t| match t {
                    Destination::Same(id) => Some(*id),
                    Destination::Below(_) => None,
                })
                .collect();
        let mut new: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
        for (id, t) in &d.to {
            match t {
                Destination::Below(p) => new.entry(*p).or_default().push(*id),
                // What an assigned segment has no counterpart for is made below that one.
                Destination::Same(p) => new
                    .entry(*p)
                    .or_default()
                    .extend(d.below(*id).map(|o| o.id).filter(|c| !d.to.contains_key(c))),
            }
        }
        let mut out = vec![Row {
            id: p.root,
            depth: 0,
            text: self.i18n.tr("Project").to_string(),
            new: false,
            assigned: false,
        }];
        fn source(
            d: &StructureSort,
            id: ObjectId,
            depth: usize,
            titles: &BTreeMap<String, String>,
            out: &mut Vec<Row>,
        ) {
            let Some(o) = d.get(id) else { return };
            out.push(Row {
                id,
                depth,
                text: name(o, titles),
                new: true,
                assigned: false,
            });
            for c in d.below(id).filter(|c| !d.to.contains_key(&c.id)) {
                source(d, c.id, depth + 1, titles, out);
            }
        }
        let mut todo: Vec<(ObjectId, usize)> = vec![(p.root, 0)];
        while let Some((id, depth)) = todo.pop() {
            if depth > 0
                && let Some(o) = doc.get(id)
            {
                out.push(Row {
                    id,
                    depth,
                    text: name(o, titles),
                    new: false,
                    assigned: assigned.contains(&id),
                });
            }
            for n in new.get(&id).into_iter().flatten() {
                source(d, *n, depth + 1, titles, &mut out);
            }
            todo.extend(
                sg::children(doc, id)
                    .into_iter()
                    .rev()
                    .map(|c| (c.id, depth + 1)),
            );
        }
        out
    }
}

/// Which of the source and project buttons was pressed.
enum Press {
    Insert,
    Assign,
    Undo,
}

/// The Select structure window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.structure_sort.take() else {
        return;
    };
    let i = state.i18n.clone();
    let titles = state.definition_titles();
    let rows = state.structure_rows(&d, &titles);
    let (mut ok, mut cancel) = (false, false);
    let mut press = None;
    let mut properties = None;
    let mut new_below = None;
    egui::Window::new(i.tr("Select structure"))
        .id(egui::Id::unique("structure_sort"))
        .collapsible(false)
        .default_width(720.0)
        .show(ctx, |ui| {
            ui.columns(2, |c| {
                c[0].strong(i.tr("Source"));
                source_ui(&mut c[0], &i, &mut d, &titles, &state.display_format());
                c[1].strong(i.tr("Project"));
                project_ui(
                    &mut c[1],
                    &i,
                    &rows,
                    state,
                    &mut d.target,
                    (&mut properties, &mut new_below),
                );
            });
            ui.separator();
            ui.horizontal(|ui| {
                let some = !d.source.is_empty();
                for (text, tip, p, on) in [
                    (
                        "Insert",
                        "The selected segments of the source go below the selected segment of the project",
                        Press::Insert,
                        some && d.target.is_some(),
                    ),
                    (
                        "Assign",
                        "The selected segment of the project takes the graphics of the selected segment of the source; again: takes that back",
                        Press::Assign,
                        some,
                    ),
                    (
                        "Undo",
                        "The selected segments go back to the source with their structure",
                        Press::Undo,
                        some,
                    ),
                ] {
                    if ui
                        .add_enabled(on, egui::Button::new(i.tr(text)))
                        .on_hover_text(i.tr(tip))
                        .clicked()
                    {
                        press = Some(p);
                    }
                }
            });
            ui.checkbox(&mut d.number, i.tr("Number segments")).on_hover_text(
                i.tr("Designations and device tags already taken get the next number"),
            );
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if let Some(p) = press {
        let result = match (&p, state.session()) {
            (Press::Insert, Some(s)) => d.insert(&s.doc),
            (Press::Assign, Some(s)) => d.assign(&s.doc),
            _ => d.undo(),
        };
        d.error = result.err();
    }
    if let Some(id) = properties {
        state.open_segment(id);
    }
    if let Some(parent) = new_below {
        match state.new_structure_segment(parent) {
            Ok(id) => {
                d.target = Some(id);
                state.open_segment(id);
            }
            Err(e) => d.error = Some(e),
        }
    }
    if cancel {
        return;
    }
    if ok {
        match state.sort_structure(&d) {
            Ok(()) => return,
            Err(e) => d.error = Some(e),
        }
    }
    state.structure_sort = Some(d);
}

/// The source: its original hierarchy, or a list.
fn source_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut StructureSort,
    titles: &BTreeMap<String, String>,
    format: &seized_core::value::DisplayFormat,
) {
    ui.horizontal(|ui| {
        for (list, text) in [(false, "Tree"), (true, "List")] {
            if ui.selectable_label(d.list == list, i.tr(text)).clicked() {
                d.list = list;
            }
        }
    });
    let mut order: Vec<(ObjectId, usize)> = Vec::new();
    let mut todo: Vec<(ObjectId, usize)> = seized_core::segment_tree::tops(&d.objects)
        .into_iter()
        .rev()
        .map(|o| (o.id, 0))
        .collect();
    while let Some((id, depth)) = todo.pop() {
        order.push((id, depth));
        let mut below: Vec<ObjectId> = d.below(id).map(|o| o.id).collect();
        below.reverse();
        todo.extend(below.into_iter().map(|c| (c, depth + 1)));
    }
    let drawn = carry::named(&d.objects);
    if d.list {
        order.retain(|(id, _)| drawn.contains(id));
    }
    let mut click = None;
    let label = |ui: &mut egui::Ui, d: &StructureSort, id: ObjectId, text: String| {
        let mut t = egui::RichText::new(text);
        if d.is_assigned(id) {
            t = t.strong();
        } else if carry::is_sorted(&d.objects, &d.to, id) {
            t = t.weak();
        }
        ui.selectable_label(d.source.contains(&id), t).clicked()
    };
    egui::ScrollArea::both()
        .id_salt("structure_source")
        .auto_shrink([false, false])
        .max_height(300.0)
        .show(ui, |ui| {
            if d.list {
                egui::Grid::new("structure_source_list")
                    .striped(true)
                    .show(ui, |ui| {
                        for h in ["Designation", "Segment definition", "Description"] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        for (id, _) in &order {
                            let Some(o) = d.get(*id) else { continue };
                            if label(ui, d, *id, o.text(sg::DESIGNATION_KEY).to_string()) {
                                click = Some(*id);
                            }
                            let definition = o.text(sg::DEFINITION_KEY);
                            ui.label(titles.get(definition).map_or(definition, String::as_str));
                            ui.label(match o.get(sg::DESCRIPTION_KEY) {
                                Some(v) => v.display(format),
                                None => String::new(),
                            });
                            ui.end_row();
                        }
                    });
                return;
            }
            for (id, depth) in &order {
                let Some(o) = d.get(*id) else { continue };
                ui.horizontal(|ui| {
                    ui.add_space(*depth as f32 * 16.0);
                    if label(ui, d, *id, name(o, titles)) {
                        click = Some(*id);
                    }
                    if d.is_assigned(*id) {
                        ui.weak(i.tr("assigned"));
                    }
                });
            }
        });
    if let Some(id) = click {
        d.select(id, ui.input(|inp| inp.modifiers.command));
    }
}

/// The project's structure, as it will be.
fn project_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    rows: &[Row],
    state: &AppState,
    target: &mut Option<ObjectId>,
    (properties, new_below): (&mut Option<ObjectId>, &mut Option<ObjectId>),
) {
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::both()
        .id_salt("structure_project")
        .auto_shrink([false, false])
        .max_height(300.0)
        .show_rows(ui, height, rows.len(), |ui, range| {
            for r in &rows[range] {
                ui.horizontal(|ui| {
                    ui.add_space(r.depth as f32 * 16.0);
                    if r.new {
                        ui.weak(&r.text);
                        ui.colored_label(ui.visuals().hyperlink_color, i.tr("new"));
                        return;
                    }
                    let mut text = egui::RichText::new(&r.text);
                    if r.assigned {
                        text = text.strong();
                    }
                    let e = ui.selectable_label(*target == Some(r.id), text);
                    if r.assigned {
                        ui.weak(i.tr("assigned"));
                    }
                    if e.clicked() || e.secondary_clicked() {
                        *target = Some(r.id);
                    }
                    e.context_menu(|ui| {
                        let doc = state.session().map(|s| &s.doc);
                        let o = doc.and_then(|d| d.get(r.id));
                        let structure = r.depth == 0
                            || doc.zip(o).is_some_and(|(d, o)| {
                                sg::basic_of(d, o) == Some(Basic::StructureSegment)
                            });
                        if ui
                            .add_enabled(
                                structure,
                                egui::Button::new(i.tr("New structure segment")),
                            )
                            .clicked()
                        {
                            *new_below = Some(r.id);
                            ui.close();
                        }
                        if ui
                            .add_enabled(r.depth > 0, egui::Button::new(i.tr("Properties")))
                            .clicked()
                        {
                            *properties = Some(r.id);
                            ui.close();
                        }
                    });
                });
            }
        });
}
