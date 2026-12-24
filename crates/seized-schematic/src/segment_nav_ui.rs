//! The pre-planning navigator (PRE-011, PRE-012, PRE-017…019; ADR-0113, ADR-0277): the
//! segments as a tree with what belongs to them, or as a list whose cells are typed in
//! place; moving, copying and linking by dragging; and the commands on the selection.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::command::Change;
use seized_core::function::Representation;
use seized_core::identifier::Block;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::page::NaturalKey;
use seized_core::planning_place::Item;
use seized_core::segment_graphics as graphics;
use seized_core::segment_tree as tree;
use seized_core::segments::{self as sg, Basic, Definition};
use seized_core::value::Value;
use seized_core::{function, function_template as ft, pct, piping, planning as pl};

use seized_store::preplanning_macro::SaveError;

use crate::device_insert_ui::DraggedPart;
use crate::i18n::I18n;
use crate::icons::{badge, ui as icon};
use crate::nav_commands::{Common, ListMode};
use crate::nav_list::Cell;
use crate::picker::FileKind;
use crate::planning_place_ui::DetailedUpdate;
use crate::state::{AppState, Dialog};

/// The settings page of what the tree shows (PRE-011, the tree view dialog).
const TREE_PAGE: &str = "User/Pre-planning navigator";

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PreplanningNav {
    /// The selected rows: segments, links and what else the tree shows; the last one
    /// clicked is last.
    pub selected: Vec<ObjectId>,
    /// Where a Shift selection starts.
    anchor: Option<ObjectId>,
    pub mode: ListMode,
    /// "New segment" asked: the definitions offered below the selection.
    pub new_segment: Option<NewSegment>,
    /// New device (planning object): the segment it goes below, the part being chosen
    /// (PRE-017).
    pub part: Option<(ObjectId, Box<crate::parts_editor::PartsEditor>)>,
    /// The part chosen, when several definitions could hold it.
    pub new_device: Option<NewDevice>,
    /// What Copy took: the segments, and their contents for Paste.
    pub copied: Vec<ObjectId>,
    pub clipboard: Vec<Object>,
    /// The segment renamed in its row, and the text typed.
    pub rename: Option<(ObjectId, String)>,
    /// Create pre-planning macro: the segments and the description typed.
    pub new_macro: Option<(Vec<ObjectId>, String)>,
    /// Insert pre-planning macro: where, the file, its description.
    pub macro_file: Option<(ObjectId, std::path::PathBuf, String)>,
    /// The tree view dialog.
    pub tree_view: bool,
}

/// New structure segment / planning object (PRE-002, PRE-003): its definition and
/// designation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewSegment {
    pub parent: Option<ObjectId>,
    pub definition: String,
    pub designation: String,
}

/// New device below `parent`: the part and the definition of its planning object.
#[derive(Debug, Clone, PartialEq)]
pub struct NewDevice {
    pub parent: ObjectId,
    pub part: (String, String),
    pub definition: String,
}

/// Rows dragged from the navigator: segments, or templates and PLC addresses of segments.
#[derive(Debug, Clone, PartialEq)]
pub struct DraggedSegments {
    pub segments: Vec<ObjectId>,
    pub items: Vec<Item>,
}

/// What a segment dropped on another one does (PRE-011, PRE-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropAs {
    Move,
    Copy,
    Link,
}

impl DropAs {
    fn of(m: egui::Modifiers) -> DropAs {
        match (m.command, m.shift) {
            (true, true) => DropAs::Link,
            (true, false) => DropAs::Copy,
            _ => DropAs::Move,
        }
    }
}

impl AppState {
    /// One undoable step whose changes may touch what users do not edit themselves: a
    /// segment's definition and its template.
    pub(crate) fn segment_system_step(
        &mut self,
        label: &str,
        changes: Vec<Change>,
    ) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// The segment last selected in the navigator; a link stands for its segment.
    pub fn selected_segment(&self) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        self.preplanning_nav
            .selected
            .iter()
            .rev()
            .filter_map(|id| doc.get(*id))
            .find_map(|o| segment_behind(doc, o))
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

    /// The name definition `name` is shown by.
    pub fn definition_title(&self, name: &str) -> String {
        self.session()
            .and_then(|s| sg::definition(&s.doc, name))
            .map(Definition::of)
            .map_or_else(
                || name.to_string(),
                |d| self.i18n.tr(&d.title(&self.lang)).to_string(),
            )
    }

    /// New segment below `parent`: the first definition allowed, the next designation.
    pub fn ask_new_segment(&mut self, parent: ObjectId) -> Result<(), String> {
        let definition = self
            .definitions_below(parent)
            .into_iter()
            .next()
            .ok_or("No segment can be inserted here")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        self.preplanning_nav.new_segment = Some(NewSegment {
            parent: Some(parent),
            designation: tree::proposed_designation(doc, parent, &definition),
            definition,
        });
        Ok(())
    }

    /// New segment (PRE-002, PRE-003): of `d.definition` below `d.parent` (the project when
    /// none).
    pub fn create_segment(&mut self, d: &NewSegment) -> Result<ObjectId, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let parent = d.parent.unwrap_or(p.root);
        let (id, change) =
            sg::new_segment(&p.session.doc, parent, &d.definition, d.designation.trim())?;
        self.segment_system_step("New segment", vec![change])?;
        self.preplanning_nav.selected = vec![id];
        Ok(id)
    }

    /// A new structure segment below `parent` (PRE-054), of the first definition allowed.
    pub(crate) fn new_structure_segment(&mut self, parent: ObjectId) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let definition = self
            .definitions_below(parent)
            .into_iter()
            .find(|n| {
                sg::definition(doc, n)
                    .is_some_and(|d| Definition::of(d).basic() == Basic::StructureSegment)
            })
            .ok_or("No structure segment can be inserted here")?;
        self.create_segment(&NewSegment {
            parent: Some(parent),
            designation: tree::proposed_designation(doc, parent, &definition),
            definition,
        })
    }

    /// New device (planning object) from part `number` `variant` below `parent` (PRE-017):
    /// made at once when one definition fits, asked for otherwise.
    pub fn ask_new_device(
        &mut self,
        parent: ObjectId,
        number: &str,
        variant: &str,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let definitions = pl::part_definitions(doc, parent);
        let definition = definitions
            .first()
            .cloned()
            .ok_or("No planning object can be placed here")?;
        let d = NewDevice {
            parent,
            part: (number.to_string(), variant.to_string()),
            definition,
        };
        if definitions.len() == 1 {
            return self.create_device(&d).map(|_| ());
        }
        self.preplanning_nav.new_device = Some(d);
        Ok(())
    }

    /// Makes the planning object of `d` and opens its dialog.
    pub fn create_device(&mut self, d: &NewDevice) -> Result<ObjectId, String> {
        self.new_device_planning_object(d.parent, &d.definition, &d.part.0, &d.part.1)
    }

    /// Whether segment `o` passes the navigator's filter (PRE-011).
    pub fn segment_passes(&self, o: &Object) -> bool {
        self.nav_passes(crate::filter_ui::NavList::Segments, o)
    }

    /// Delete (PRE-012): segments with their sub-branches and the links to them; links,
    /// PLC addresses and templates alone; non-assigned detailed planning functions.
    pub fn delete_segments(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = tree::delete(doc, ids);
        self.segment_system_step("Delete segments", changes)?;
        self.preplanning_nav.selected.retain(|x| !ids.contains(x));
        Ok(())
    }

    /// Number PCT loops (PRE-040): the loops and loop functions of segments `ids` and their
    /// branches, loops first so their functions can take the new numbers; how many changed.
    pub fn number_pct_loops(&mut self, ids: &[ObjectId]) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let n = pct::Numbering::from_settings(&self.settings);
        let changes = pct::number_branch(doc, ids, &n);
        let count = changes
            .iter()
            .filter(|c| matches!(c, Change::SetProp { key, .. } if key == pct::NUMBER_KEY))
            .count();
        self.segment_system_step("Number PCT loops", changes)?;
        Ok(count)
    }

    /// Duplicate (PRE-012): each segment with its sub-structure, numbers incremented; the
    /// copies.
    pub fn duplicate_segments(&mut self, ids: &[ObjectId]) -> Result<Vec<ObjectId>, String> {
        let loops = pct::Numbering::from_settings(&self.settings);
        let mut scratch = self.session().ok_or("no project is open")?.doc.clone();
        let (mut copies, mut changes) = (Vec::new(), Vec::new());
        for id in ids {
            // Each copy counts on from the ones before it.
            let (copy, made) = tree::duplicate(&scratch, *id, &loops)?;
            for c in &made {
                seized_core::compress::apply_to(&mut scratch, c);
            }
            copies.push(copy);
            changes.extend(made);
        }
        self.segment_system_step("Duplicate segment", changes)?;
        self.preplanning_nav.selected = copies.clone();
        Ok(copies)
    }

    /// Copy (PRE-012): segments `ids` with everything below them, for Paste and Insert link.
    pub fn copy_segments(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let segments = segments_of(doc, ids);
        if segments.is_empty() {
            return Err("Select segments: a link is not copied alone".into());
        }
        let contents = tree::contents(doc, &segments);
        self.preplanning_nav.clipboard = contents;
        self.preplanning_nav.copied = segments;
        Ok(())
    }

    /// Paste (PRE-012): what was copied below `parent`, numbers raised where they are taken.
    pub fn paste_segments(&mut self, parent: ObjectId) -> Result<Vec<ObjectId>, String> {
        let objects = self.preplanning_nav.clipboard.clone();
        self.insert_segments("Paste segments", parent, &objects, tree::Numbers::WhenTaken)
    }

    fn insert_segments(
        &mut self,
        label: &str,
        parent: ObjectId,
        objects: &[Object],
        how: tree::Numbers,
    ) -> Result<Vec<ObjectId>, String> {
        let loops = pct::Numbering::from_settings(&self.settings);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (tops, changes) = tree::insert(doc, parent, objects, how, &loops)?;
        self.segment_system_step(label, changes)?;
        self.preplanning_nav.selected = tops.clone();
        Ok(tops)
    }

    /// Insert link (PRE-018): each of segments `targets` linked below `parent`.
    pub fn insert_segment_links(
        &mut self,
        parent: ObjectId,
        targets: &[ObjectId],
    ) -> Result<Vec<ObjectId>, String> {
        if targets.is_empty() {
            return Err("Copy the segment to link first".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (ids, changes) = targets
            .iter()
            .map(|t| sg::new_link(doc, parent, *t))
            .collect::<Result<(Vec<_>, Vec<_>), _>>()?;
        self.segment_system_step("Insert link", changes)?;
        Ok(ids)
    }

    /// Segments `ids` dropped on `parent` (PRE-011, PRE-018).
    pub fn drop_segments(
        &mut self,
        parent: ObjectId,
        ids: &[ObjectId],
        how: DropAs,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        match how {
            DropAs::Move => {
                let changes = tree::move_to(doc, ids, parent)?;
                let changes =
                    seized_core::planning_update::with_moved_tags(doc, changes, &self.completion());
                self.segment_system_step("Move segments", changes)
            }
            DropAs::Copy => {
                let objects = tree::contents(doc, &segments_of(doc, ids));
                self.insert_segments("Copy segments", parent, &objects, tree::Numbers::WhenTaken)
                    .map(|_| ())
            }
            DropAs::Link => {
                let targets = segments_of(doc, ids);
                self.insert_segment_links(parent, &targets).map(|_| ())
            }
        }
    }

    /// Change segment definition (PRE-005).
    pub fn change_segment_definition(
        &mut self,
        ids: &[ObjectId],
        name: &str,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = tree::change_definition(doc, ids, name)?;
        self.segment_system_step("Change segment definition", changes)
    }

    /// Rename (PRE-012): a segment's designation, the identifiers that follow it with it.
    pub fn rename_segment(&mut self, id: ObjectId, designation: &str) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = tree::rename(doc, id, designation)?;
        self.segment_system_step("Rename segment", changes)
    }

    /// Disconnect (PRE-011): the detailed planning objects `ids` name no segment any more.
    pub fn disconnect_detailed(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = ids
            .iter()
            .filter(|id| {
                doc.get(**id)
                    .is_some_and(|o| pl::linked_segment(o).is_some())
            })
            .flat_map(|id| seized_core::planning_place::split(*id))
            .collect();
        self.segment_system_step("Split", changes)
    }

    /// A list cell typed in place (PRE-011): property `key` of segment `id`.
    pub fn set_segment_cell(&mut self, id: ObjectId, key: &str, text: &str) -> Result<(), String> {
        if key == sg::DESIGNATION_KEY {
            return self.rename_segment(id, text);
        }
        let s = self.session().ok_or("no project is open")?;
        let o = s.doc.get(id).ok_or("No such segment")?;
        let def = s
            .registry
            .get(sg::CLASS, key)
            .ok_or("No such property")?
            .clone();
        let value =
            seized_core::props::parse_typed(&def, text, o.get(key), &self.display_format())?;
        if o.get(key) == value.as_ref() {
            return Ok(());
        }
        self.set_property(&[id], key, 0, value)
    }

    /// Create pre-planning macro (PRE-019): segments `ids` with their sub-structure, the
    /// file asked for (the file dialog asks before it overwrites one).
    pub fn save_segments_as_macro(
        &mut self,
        ids: &[ObjectId],
        description: &str,
    ) -> Result<bool, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let segments = segments_of(doc, ids);
        let name = segments
            .first()
            .and_then(|id| doc.get(*id))
            .map(|o| o.text(sg::DESIGNATION_KEY).to_string())
            .ok_or("Select a segment")?;
        let objects = tree::contents(doc, &segments);
        let name = seized_store::harness_library::file_stem(&name);
        let extension = seized_store::preplanning_macro::EXTENSION;
        let Some(file) = self.picker.save_file(
            &self.macros_dir,
            &format!("{name}.{extension}"),
            FileKind::PreplanningMacro,
        ) else {
            return Ok(false);
        };
        // The file dialog asked before an existing file was chosen, not about the name it
        // gets here.
        let named = file.extension().is_some_and(|e| e == extension);
        let file = if named {
            file
        } else {
            file.with_added_extension(extension)
        };
        match seized_store::preplanning_macro::save(&file, description, &objects, named) {
            Ok(()) => Ok(true),
            Err(SaveError::Exists) => Err(format!("{} exists already", file.display())),
            Err(SaveError::Failed(e)) => Err(e),
        }
    }

    /// Insert pre-planning macro (PRE-019): the macro at `path` below segment `parent`.
    pub fn insert_preplanning_macro(
        &mut self,
        parent: ObjectId,
        path: &std::path::Path,
    ) -> Result<Vec<ObjectId>, String> {
        let (_, objects) = seized_store::preplanning_macro::read(path)?;
        self.insert_segments(
            "Insert pre-planning macro",
            parent,
            &objects,
            tree::Numbers::Keep,
        )
    }

    /// Go to (cross-referenced) and Go to (all representation types) (PRE-012): the
    /// placements of segment `id` and the functions linked to it fill the Go to list, only
    /// those on schematic pages when `functions` alone are asked for; the first is shown.
    pub fn go_to_segment(&mut self, id: ObjectId, functions: bool) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut list: Vec<ObjectId> = Vec::new();
        if !functions {
            list.extend(graphics::placements_of(doc, id).iter().map(|o| o.id));
        }
        list.extend(pl::linked_functions(doc, id).into_iter().filter(|f| {
            doc.get(*f)
                .is_some_and(|o| function::Function(o).is_placed(doc))
        }));
        let first = *list.first().ok_or("The segment is placed nowhere")?;
        self.show_go_to_list(list);
        self.go_to_object(first)
    }
}

/// The segments among `ids`.
fn segments_of(doc: &Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    ids.iter()
        .copied()
        .filter(|id| doc.get(*id).is_some_and(|o| o.class == sg::CLASS))
        .collect()
}

/// The segment a row's object is or stands for: a link's target, the superior of a PLC
/// address or a function template.
fn segment_behind(doc: &Document, o: &Object) -> Option<ObjectId> {
    match o.class.as_str() {
        sg::CLASS => Some(o.id),
        sg::LINK_CLASS => sg::link_target(o),
        pl::PLC_CLASS | ft::CLASS => o
            .parent
            .filter(|p| doc.get(*p).is_some_and(|p| p.class == sg::CLASS)),
        _ => pl::linked_segment(o).filter(|s| doc.get(*s).is_some()),
    }
}

/// What a tree row stands for.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Segment,
    Link,
    /// A connection planning object under its source (PRE-018): shown, not stored.
    AutomaticLink,
    Plc,
    /// A function template of this segment; read-only when it comes from its part.
    Template(ObjectId),
    Function,
    /// A structure box of the segment on a P&I page.
    StructureBox,
    Page,
    Document(String),
    /// The collecting node of the non-assigned detailed planning.
    Unassigned,
}

/// A row of the tree with what is below it.
#[derive(Debug, Clone, PartialEq)]
struct Node {
    id: ObjectId,
    kind: Kind,
    text: String,
    children: Vec<Node>,
}

/// What the tree shows below segments (PRE-011, the tree view dialog).
struct Shown {
    plc: bool,
    templates: bool,
    functions: bool,
    boxes: bool,
    connections: bool,
    pages: bool,
    documents: bool,
}

/// Builds the tree's rows from what the project holds, looked up once for all of them.
struct Builder<'a> {
    state: &'a AppState,
    doc: &'a Document,
    ctx: seized_core::derived::Context<'a>,
    formats: BTreeMap<String, Option<seized_core::block_format::BlockFormat>>,
    shown: Shown,
    functions: BTreeMap<ObjectId, Vec<&'a Object>>,
    boxes: BTreeMap<ObjectId, Vec<&'a Object>>,
    connections: BTreeMap<ObjectId, Vec<&'a Object>>,
}

impl<'a> Builder<'a> {
    fn new(state: &'a AppState) -> Option<Builder<'a>> {
        let doc = &state.session()?.doc;
        let on = |k: &str| state.settings.bool(&format!("user.pre_planning.tree.{k}"));
        let shown = Shown {
            plc: on("plc"),
            templates: on("templates"),
            functions: on("functions"),
            boxes: on("structure_boxes"),
            connections: on("connection_links"),
            pages: on("pages"),
            documents: on("documents"),
        };
        let formats = sg::definitions(doc)
            .into_iter()
            .map(|d| {
                let text = d.text(sg::FORMAT_KEY);
                let format = (!text.is_empty())
                    .then(|| seized_core::block_format::BlockFormat::from_text(text).ok())
                    .flatten();
                (d.text(sg::NAME_KEY).to_string(), format)
            })
            .collect();
        let mut b = Builder {
            state,
            doc,
            ctx: state.derived()?,
            formats,
            functions: BTreeMap::new(),
            boxes: BTreeMap::new(),
            connections: BTreeMap::new(),
            shown,
        };
        if b.shown.functions {
            for f in doc.of_class(function::CLASS) {
                if let Some(s) = pl::linked_segment(f) {
                    b.functions.entry(s).or_default().push(f);
                }
            }
        }
        if b.shown.boxes {
            for p in doc.of_class(graphics::CLASS) {
                let on_pid = p.parent.is_some_and(|page| state.is_pid_page(page));
                if let Some(s) = graphics::segment_of(p).filter(|_| on_pid) {
                    b.boxes.entry(s).or_default().push(p);
                }
            }
        }
        if b.shown.connections {
            for c in doc.of_class(sg::CLASS) {
                if let Some(s) = graphics::end_of(c, graphics::SOURCE_KEY) {
                    b.connections.entry(s).or_default().push(c);
                }
            }
        }
        Some(b)
    }

    /// The text of a segment (EDT-054): its definition's display format, or designation and
    /// description.
    fn segment_text(&self, o: &Object) -> String {
        if let Some(Some(f)) = self.formats.get(o.text(sg::DEFINITION_KEY)) {
            return f.evaluate(&self.ctx, o);
        }
        let lang = &self.state.lang;
        let description = match o.get(sg::DESCRIPTION_KEY) {
            Some(Value::MlText(m)) => m.get(lang, lang).unwrap_or(""),
            _ => "",
        };
        [o.text(sg::DESIGNATION_KEY), description]
            .iter()
            .filter(|t| !t.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("  ")
    }

    fn leaf(&self, id: ObjectId, kind: Kind, text: String) -> Node {
        Node {
            id,
            kind,
            text,
            children: Vec::new(),
        }
    }

    fn function(&self, f: &Object) -> Node {
        let tag = seized_core::device_tag::shown(self.doc, f, &self.state.completion());
        let tag = if tag.is_empty() {
            self.state.i18n.tr("Without DT").to_string()
        } else {
            tag
        };
        self.leaf(f.id, Kind::Function, tag)
    }

    fn page(&self, id: ObjectId) -> Node {
        let name = self
            .doc
            .get(id)
            .map(|p| seized_core::page::PageRef(p).full_name(&self.state.page_structure))
            .unwrap_or_default();
        self.leaf(id, Kind::Page, name)
    }

    fn segment(&self, o: &'a Object) -> Node {
        let mut children = self.below(o.id);
        if self.shown.plc {
            for r in pl::plc_rows(self.doc, o.id) {
                let address = r.text(pl::ADDRESS_KEY);
                let symbolic = pl::symbolic_address(self.doc, r);
                let text = [address, symbolic.as_str()]
                    .iter()
                    .filter(|t| !t.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join("  ");
                let text = if text.is_empty() {
                    self.state.i18n.tr("PLC address").to_string()
                } else {
                    text
                };
                children.push(self.leaf(r.id, Kind::Plc, text));
            }
        }
        if self.shown.templates {
            for (t, _) in pl::templates(self.doc, o) {
                let name = template_definition(t).map_or_else(
                    || t.text(ft::DEFINITION_KEY).to_string(),
                    |d| self.state.i18n.tr(d.name()).to_string(),
                );
                children.push(self.leaf(t.id, Kind::Template(o.id), name));
            }
        }
        for p in self.boxes.get(&o.id).into_iter().flatten() {
            let page = p.parent.map(|p| self.page(p).text).unwrap_or_default();
            children.push(self.leaf(p.id, Kind::StructureBox, page));
        }
        for f in self.functions.get(&o.id).into_iter().flatten() {
            children.push(self.function(f));
        }
        if self.shown.pages {
            children.extend(pl::pages(self.doc, o).into_iter().map(|p| self.page(p)));
        }
        if self.shown.documents {
            for d in pl::documents(o) {
                let name = if d.designation.is_empty() {
                    d.file.clone()
                } else {
                    d.designation.clone()
                };
                children.push(self.leaf(o.id, Kind::Document(d.file), name));
            }
        }
        Node {
            id: o.id,
            kind: Kind::Segment,
            text: self.segment_text(o),
            children,
        }
    }

    /// Segments and links below `parent`: a segment the filter refuses hides with its
    /// descendants.
    fn below(&self, parent: ObjectId) -> Vec<Node> {
        let mut out: Vec<Node> = sg::children(self.doc, parent)
            .into_iter()
            .filter(|o| self.state.segment_passes(o))
            .map(|o| self.segment(o))
            .collect();
        let doc = self.doc;
        let target = |t: &Object| sg::full_designation(doc, t);
        let mut links: Vec<Node> = self
            .doc
            .children(parent)
            .filter(|l| sg::is_link(l))
            .filter_map(|l| Some((l, self.doc.get(sg::link_target(l)?)?)))
            .map(|(l, t)| self.leaf(l.id, Kind::Link, target(t)))
            .collect();
        links.extend(
            self.connections
                .get(&parent)
                .into_iter()
                .flatten()
                .map(|c| self.leaf(c.id, Kind::AutomaticLink, target(c))),
        );
        links.sort_by(|a, b| NaturalKey::new(&a.text).cmp(&NaturalKey::new(&b.text)));
        out.extend(links);
        out
    }

    /// The whole tree: the project's segments, then the non-assigned detailed planning.
    fn rows(&self, root: ObjectId) -> Vec<Node> {
        let mut out = self.below(root);
        let left = tree::unassigned(self.doc);
        if !left.is_empty() {
            out.push(Node {
                id: root,
                kind: Kind::Unassigned,
                text: self
                    .state
                    .i18n
                    .tr("Non-assigned detailed planning")
                    .to_string(),
                children: left
                    .into_iter()
                    .map(|o| match o.class.as_str() {
                        seized_core::props::class::PAGE => self.page(o.id),
                        _ => self.function(o),
                    })
                    .collect(),
            });
        }
        out
    }
}

/// Whether segment `o` is shown apart from its superior (PRE-011): placed more than once,
/// or on a page of the superior's box but outside of it.
fn placed_apart(doc: &Document, o: &Object) -> bool {
    let mine = graphics::placements_of(doc, o.id);
    if mine.len() > 1 {
        return true;
    }
    let (Some(p), Some(parent)) = (mine.first(), o.parent) else {
        return false;
    };
    let Some(page) = p.parent else { return false };
    let beside = graphics::placements_of(doc, parent)
        .iter()
        .any(|x| x.parent == Some(page));
    beside
        && seized_core::graphics::shape_of(p).is_some_and(|s| {
            graphics::container(doc, page, s, Some(o.id)).and_then(graphics::segment_of)
                != Some(parent)
        })
}

/// The icons before a row (PRE-011).
fn icons(ui: &mut egui::Ui, i: &I18n, doc: &Document, n: &Node) {
    let Some(o) = doc.get(n.id) else { return };
    let mut show = |key: &str, tip: &str| {
        badge(ui, key, i.tr(tip));
    };
    match &n.kind {
        Kind::Segment => {
            if let Some(d) = sg::definition_of(doc, o).map(Definition::of) {
                crate::segment_icon::show(ui, i, &d);
            }
            let mut show = |key: &str, tip: &str| {
                badge(ui, key, i.tr(tip));
            };
            if !o
                .text(seized_core::segment_template::SEGMENT_KEY)
                .is_empty()
            {
                show(icon::FAVORITE, "Has a segment template");
            }
            if placed_apart(doc, o) {
                show(
                    icon::SEGMENT_PLACED_SEVERAL,
                    "Placed several times or outside its superior's box",
                );
            }
            if !o.text(pl::MACRO_KEY).trim().is_empty() {
                show(icon::SEGMENT_MACRO, "Holds a macro");
            }
        }
        Kind::Link => show(icon::SEGMENT_LINK, "Link"),
        Kind::AutomaticLink => show(icon::SEGMENT_LINK, "Connection planning object"),
        Kind::Plc => show(icon::SEGMENT_PLC_ADDRESS, "PLC address"),
        Kind::Template(_) if template_definition(o).is_some_and(|d| d.main) => {
            show(icon::TEMPLATE_MAIN, "Function template (main function)");
        }
        Kind::Template(_) => show(
            icon::TEMPLATE_AUXILIARY,
            "Function template (auxiliary function)",
        ),
        Kind::Function if piping::is(o) => show(icon::PIPING_DEFINITION, "Piping definition point"),
        Kind::Function if piping::is_flange(o) => {
            show(icon::PIPING_DEFINITION, "Piping connection point");
        }
        Kind::Function => show(icon::DEVICE, "Function"),
        Kind::StructureBox => show(icon::PAGE_PID, "Structure box on a P&I diagram"),
        Kind::Page => {
            let t = seized_core::page::PageRef(o).page_type();
            show(icon::page_type(t), "Page");
        }
        Kind::Document(file) => show(icon::file_kind(file), "External document"),
        Kind::Unassigned => show(icon::SEGMENT_UNASSIGNED, "Non-assigned detailed planning"),
    }
}

/// What a row or its menu asks for; `Vec<ObjectId>` are selected rows.
enum Ask {
    New(ObjectId),
    NewDevice(ObjectId),
    /// On the page shown, as this representation type.
    Place(Vec<Item>, Option<Representation>),
    PlaceMacro(ObjectId),
    Generate(Vec<ObjectId>),
    Assign(Vec<Item>),
    Split,
    SaveMacro(Vec<ObjectId>),
    InsertMacro(ObjectId),
    Copy(Vec<ObjectId>),
    Paste(ObjectId),
    Link(ObjectId),
    Duplicate(Vec<ObjectId>),
    Rename(ObjectId),
    ChangeDefinition(Vec<ObjectId>, String),
    /// PRE-009: exchange source and target of a connection planning object.
    Exchange(ObjectId),
    /// PRE-024: the Update detailed planning dialog.
    UpdateDetailed(Vec<ObjectId>),
    /// PRE-037: the import dialog below this segment.
    Import(ObjectId),
    /// PRE-030: the template assignments removed, reset; a template made of a segment.
    RemoveTemplate(Vec<ObjectId>),
    ResetTemplate(Vec<ObjectId>),
    NewTemplate(ObjectId),
    /// PRE-033: the protection dialog.
    Protection(Vec<ObjectId>),
    /// PRE-040: number the PCT loops and loop functions of the branches.
    NumberLoops(Vec<ObjectId>),
    Delete(Vec<ObjectId>),
    /// Detailed planning functions deleted, their assignment taken away.
    DeleteFunctions(Vec<ObjectId>),
    Disconnect(Vec<ObjectId>),
    Properties(ObjectId),
    /// Select this segment: a link's target, a connection planning object.
    Select(ObjectId),
    /// Segment's cross-references: with its boxes, or functions only.
    GoToSegment(ObjectId, bool),
    GoToObject(ObjectId),
    Open(String),
    TreeView,
    Common(Common),
}

/// What placing or assigning rows `ids` takes: segments (a link's own), PLC addresses, and
/// templates, those of a part belonging to segment `owner`.
fn items_of(doc: &Document, ids: &[ObjectId], owner: Option<ObjectId>) -> Vec<Item> {
    ids.iter()
        .filter_map(|id| {
            let o = doc.get(*id)?;
            match o.class.as_str() {
                sg::CLASS => Some(Item::segment(o.id)),
                sg::LINK_CLASS => sg::link_target(o).map(Item::segment),
                pl::PLC_CLASS | ft::CLASS => Some(Item {
                    segment: segment_behind(doc, o).or(owner)?,
                    part: Some(o.id),
                }),
                _ => None,
            }
        })
        .collect()
}

/// Place and Place as (PRE-020): the representation type is chosen here, independent of the
/// page.
fn place_menu(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    items: &[Item],
    ask: &mut Option<Ask>,
) {
    let on = state.can_edit() && state.selected_page.is_some() && !items.is_empty();
    if ui
        .add_enabled(on, egui::Button::new(i.tr("Place")))
        .clicked()
    {
        *ask = Some(Ask::Place(items.to_vec(), None));
        ui.close();
    }
    ui.add_enabled_ui(on, |ui| {
        ui.menu_button(i.tr("Place as"), |ui| {
            for r in PLACED_AS {
                if ui.button(i.tr(r.label())).clicked() {
                    *ask = Some(Ask::Place(items.to_vec(), Some(r)));
                    ui.close();
                }
            }
        });
    });
}

/// The representation types functions are placed in (PRE-020).
const PLACED_AS: [Representation; 7] = [
    Representation::MultiLine,
    Representation::SingleLine,
    Representation::Overview,
    Representation::PAndI,
    Representation::FluidPower,
    Representation::Topology,
    Representation::Functional,
];

/// The menu of row `n` for the selected rows `these`.
fn menu(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    id: ObjectId,
    kind: &Kind,
    these: &[ObjectId],
    ask: &mut Option<Ask>,
) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let edit = state.can_edit();
    let item = |ui: &mut egui::Ui, ask: &mut Option<Ask>, enabled: bool, label: &str, a: Ask| {
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr(label)))
            .clicked()
        {
            *ask = Some(a);
            ui.close();
        }
    };
    match kind {
        Kind::Segment => {}
        Kind::Link => {
            // Commands on a link act on the segment (PRE-018); nothing goes below it.
            if let Some(t) = doc.get(id).and_then(sg::link_target) {
                item(ui, ask, true, "Go to (cross-referenced)", Ask::Select(t));
                item(ui, ask, true, "Properties", Ask::Properties(t));
            }
            item(ui, ask, edit, "Delete", Ask::Delete(these.to_vec()));
            return;
        }
        Kind::AutomaticLink => {
            item(ui, ask, true, "Go to (cross-referenced)", Ask::Select(id));
            item(ui, ask, true, "Properties", Ask::Properties(id));
            return;
        }
        Kind::Plc | Kind::Template(_) => {
            let owner = match kind {
                Kind::Template(s) => Some(*s),
                _ => None,
            };
            let segment = owner.or_else(|| doc.get(id).and_then(|o| segment_behind(doc, o)));
            let items = items_of(doc, these, owner);
            place_menu(ui, i, state, &items, ask);
            // A template of the segment's part belongs to the part.
            let own = doc
                .get(id)
                .is_some_and(|o| o.parent == segment && segment.is_some());
            item(ui, ask, edit, "Assign", Ask::Assign(items));
            if let Some(s) = segment {
                item(ui, ask, true, "Properties", Ask::Properties(s));
            }
            item(ui, ask, edit && own, "Delete", Ask::Delete(these.to_vec()));
            return;
        }
        Kind::Function | Kind::Page => {
            item(ui, ask, true, "Go to (graphic)", Ask::GoToObject(id));
            item(ui, ask, edit, "Disconnect", Ask::Disconnect(these.to_vec()));
            item(
                ui,
                ask,
                edit && *kind == Kind::Function,
                "Delete",
                Ask::DeleteFunctions(these.to_vec()),
            );
            return;
        }
        Kind::StructureBox => {
            item(ui, ask, true, "Go to (graphic)", Ask::GoToObject(id));
            return;
        }
        Kind::Document(file) => {
            item(ui, ask, true, "Open", Ask::Open(file.clone()));
            return;
        }
        Kind::Unassigned => return,
    }
    let Some(o) = doc.get(id) else { return };
    let segments = segments_of(doc, these);
    item(ui, ask, edit, "New segment…", Ask::New(id));
    item(
        ui,
        ask,
        edit && !pl::part_definitions(doc, id).is_empty(),
        "New device (planning object)…",
        Ask::NewDevice(id),
    );
    item(ui, ask, edit, "Rename", Ask::Rename(id));
    item(ui, ask, true, "Copy", Ask::Copy(segments.clone()));
    item(
        ui,
        ask,
        edit && !state.preplanning_nav.clipboard.is_empty(),
        "Paste",
        Ask::Paste(id),
    );
    item(
        ui,
        ask,
        edit && !state.preplanning_nav.copied.is_empty() && !state.preplanning_nav.mode.list,
        "Insert link",
        Ask::Link(id),
    );
    item(ui, ask, edit, "Duplicate", Ask::Duplicate(segments.clone()));
    item(ui, ask, edit, "Delete", Ask::Delete(these.to_vec()));
    item(ui, ask, true, "Properties", Ask::Properties(id));
    ui.separator();
    let others = tree::exchangeable(doc, &segments);
    ui.add_enabled_ui(edit && !others.is_empty(), |ui| {
        ui.menu_button(i.tr("Change segment definition"), |ui| {
            for name in &others {
                let a = Ask::ChangeDefinition(segments.clone(), name.clone());
                item(ui, ask, true, &state.definition_title(name), a);
            }
        });
    });
    item(
        ui,
        ask,
        edit,
        "Number PCT loops",
        Ask::NumberLoops(segments.clone()),
    );
    if graphics::is_connection_object(doc, o) {
        item(
            ui,
            ask,
            edit,
            "Exchange source and target",
            Ask::Exchange(id),
        );
    }
    item(
        ui,
        ask,
        edit,
        "Protection…",
        Ask::Protection(segments.clone()),
    );
    ui.menu_button(i.tr("Segment template"), |ui| {
        let templated = segments.iter().filter_map(|s| doc.get(*s)).any(|o| {
            !o.text(seized_core::segment_template::SEGMENT_KEY)
                .is_empty()
        });
        item(
            ui,
            ask,
            edit,
            "New segment template from segment",
            Ask::NewTemplate(id),
        );
        item(
            ui,
            ask,
            edit && templated,
            "Reset to segment template",
            Ask::ResetTemplate(segments.clone()),
        );
        item(
            ui,
            ask,
            edit && templated,
            "Remove segment template",
            Ask::RemoveTemplate(segments.clone()),
        );
    });
    ui.separator();
    // PRE-020, PRE-021, PRE-024, PRE-025, PRE-037: detailed planning.
    let items: Vec<Item> = segments.iter().copied().map(Item::segment).collect();
    place_menu(ui, i, state, &items, ask);
    let has_macro = |id: &ObjectId| {
        doc.get(*id)
            .is_some_and(|o| state.planning_macro(doc, o).is_some())
    };
    item(
        ui,
        ask,
        edit && state.selected_page.is_some() && has_macro(&id),
        "Place macro…",
        Ask::PlaceMacro(id),
    );
    item(
        ui,
        ask,
        edit && segments.iter().any(has_macro),
        "Generate new page from macro",
        Ask::Generate(segments.iter().copied().filter(has_macro).collect()),
    );
    item(
        ui,
        ask,
        edit,
        "Update detailed planning…",
        Ask::UpdateDetailed(segments.clone()),
    );
    item(ui, ask, edit, "Import pre-planning data…", Ask::Import(id));
    item(ui, ask, edit, "Assign", Ask::Assign(items));
    item(ui, ask, edit, "Split", Ask::Split);
    ui.separator();
    item(
        ui,
        ask,
        true,
        "Create pre-planning macro…",
        Ask::SaveMacro(segments.clone()),
    );
    item(
        ui,
        ask,
        edit,
        "Insert pre-planning macro…",
        Ask::InsertMacro(id),
    );
    ui.separator();
    item(
        ui,
        ask,
        true,
        "Go to (cross-referenced)",
        Ask::GoToSegment(id, false),
    );
    item(
        ui,
        ask,
        true,
        "Go to (detailed planning)",
        Ask::GoToSegment(id, true),
    );
    item(ui, ask, true, "Tree view…", Ask::TreeView);
    if let Some(c) = crate::nav_commands::menu(
        ui,
        i,
        &segments,
        crate::nav_commands::Rows::Other,
        Some(&state.preplanning_nav.mode),
    ) {
        *ask = Some(Ask::Common(c));
    }
}

fn view(state: &mut AppState) -> (&mut ListMode, &mut Vec<ObjectId>) {
    let nav = &mut state.preplanning_nav;
    (&mut nav.mode, &mut nav.selected)
}

fn run(state: &mut AppState, a: Ask) {
    let r = match a {
        Ask::New(parent) => state.ask_new_segment(parent),
        Ask::NewDevice(parent) => state.part_chooser().map(|ed| {
            state.preplanning_nav.part = Some((parent, ed));
        }),
        Ask::Place(items, shown) => state.place_preplanned(&items, shown),
        Ask::PlaceMacro(id) => state.place_segment_macro(id),
        Ask::Generate(ids) => state.generate_from_macros(&ids, None),
        Ask::Assign(items) => state.start_assigning(items),
        Ask::Split => state.split_selection(),
        Ask::SaveMacro(ids) => {
            state.preplanning_nav.new_macro = Some((ids, String::new()));
            Ok(())
        }
        Ask::InsertMacro(parent) => state.choose_preplanning_macro(parent),
        Ask::Copy(ids) => state.copy_segments(&ids),
        Ask::Paste(parent) => state.paste_segments(parent).map(|_| ()),
        Ask::Link(parent) => {
            let targets = state.preplanning_nav.copied.clone();
            state.insert_segment_links(parent, &targets).map(|_| ())
        }
        Ask::Duplicate(ids) => state.duplicate_segments(&ids).map(|_| ()),
        Ask::Rename(id) => {
            let text = state
                .session()
                .and_then(|s| s.doc.get(id))
                .map(|o| o.text(sg::DESIGNATION_KEY).to_string());
            state.preplanning_nav.rename = text.map(|t| (id, t));
            state.preplanning_nav.mode.list = false;
            Ok(())
        }
        Ask::ChangeDefinition(ids, name) => state.change_segment_definition(&ids, &name),
        Ask::Exchange(id) => state.exchange_segment_ends(id),
        Ask::UpdateDetailed(ids) => {
            state.dialog = Some(Dialog::UpdateDetailed(DetailedUpdate {
                segments: ids,
                ..Default::default()
            }));
            Ok(())
        }
        Ask::Import(id) => {
            state.open_import(id);
            Ok(())
        }
        Ask::RemoveTemplate(ids) => state.unassign_templates(&ids),
        Ask::ResetTemplate(ids) => state.reset_to_templates(&ids),
        Ask::NewTemplate(id) => state.template_from_segment(id).map(|_| ()),
        Ask::Protection(ids) => state.open_protection(ids),
        Ask::NumberLoops(ids) => state.number_pct_loops(&ids).map(|_| ()),
        Ask::Delete(ids) => state.delete_segments(&ids),
        Ask::DeleteFunctions(ids) => state.delete_functions(&ids),
        Ask::Disconnect(ids) => state.disconnect_detailed(&ids),
        Ask::Properties(id) => {
            state.open_segment(id);
            Ok(())
        }
        Ask::Select(id) => {
            state.preplanning_nav.selected = vec![id];
            Ok(())
        }
        Ask::GoToSegment(id, functions) => state.go_to_segment(id, functions),
        Ask::GoToObject(id) => state.go_to_object(id),
        Ask::Open(file) => {
            if state.open_document(&file) {
                Ok(())
            } else {
                Err(format!("{file} cannot be opened"))
            }
        }
        Ask::TreeView => {
            state.preplanning_nav.tree_view = true;
            Ok(())
        }
        Ask::Common(c) => {
            crate::nav_commands::run(state, c, Some(view));
            Ok(())
        }
    };
    if let Err(e) = r {
        state.status = e;
    }
}

impl AppState {
    /// Place (PRE-012, PRE-020): `items` on the open page, as the page's type asks for, or
    /// as representation type `shown`.
    pub fn place_preplanned(
        &mut self,
        items: &[Item],
        shown: Option<Representation>,
    ) -> Result<(), String> {
        let page = self.selected_page.ok_or("Open the page to place on")?;
        let id = items.first().ok_or("Select a segment")?.segment;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let piping = doc
            .get(id)
            .is_some_and(|o| sg::basic_of(doc, o) == Some(Basic::PipingPlanningObject));
        if self.is_pid_page(page) && piping {
            // PRE-046: onto a line of the P&I page.
            self.start_tool(crate::tools::Tool::PlacePipingPoint { object: Some(id) });
            return Ok(());
        }
        // PRE-022, PRE-044, PRE-045: boxes and instruments, or the segment's macro for them.
        if self.is_segment_page(page) {
            if self.start_graphical_macro(page, id)? {
                return Ok(());
            }
            return self.start_segment_box(id);
        }
        self.place_planning_items(page, items, shown).map(|_| ())
    }

    /// Rows of the navigator dropped on the page shown (PRE-020): a planning object with a
    /// macro places it, everything else its functions; segment pages take the segment.
    pub fn drop_preplanned(&mut self, items: &[Item]) -> Result<(), String> {
        if let [
            Item {
                segment,
                part: None,
            },
        ] = items
            && let Some(page) = self.selected_page
            && !self.is_segment_page(page)
            && let Some(doc) = self.session().map(|s| &s.doc)
            && doc
                .get(*segment)
                .is_some_and(|o| self.planning_macro(doc, o).is_some())
        {
            return self.place_segment_macro(*segment);
        }
        self.place_preplanned(items, None)
    }

    /// Insert pre-planning macro (PRE-019): the file asked for, its description shown
    /// before it goes below `parent`.
    fn choose_preplanning_macro(&mut self, parent: ObjectId) -> Result<(), String> {
        let Some(file) = self
            .picker
            .open_file(&self.macros_dir, FileKind::PreplanningMacro)
        else {
            return Ok(());
        };
        let (description, _) = seized_store::preplanning_macro::read(&file)?;
        self.preplanning_nav.macro_file = Some((parent, file, description));
        Ok(())
    }
}

/// The navigator's fields for what a command still needs to know.
fn questions(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, root: ObjectId) {
    let buttons = |ui: &mut egui::Ui| {
        ui.horizontal(|ui| {
            let ok = ui.button(i.tr("OK")).clicked();
            let cancel = ui.button(i.tr("Cancel")).clicked();
            (ok || cancel).then_some(ok)
        })
        .inner
    };
    if let Some(mut n) = state.preplanning_nav.new_segment.clone() {
        let parent = n.parent.unwrap_or(root);
        let before = n.definition.clone();
        definition_choice(
            state,
            ui,
            i,
            &state.definitions_below(parent),
            &mut n.definition,
        );
        if n.definition != before
            && let Some(s) = state.session()
        {
            n.designation = tree::proposed_designation(&s.doc, parent, &n.definition);
        }
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Designation"));
            ui.text_edit_singleline(&mut n.designation)
                .labelled_by(l.id);
        });
        let r = answer(state, buttons(ui), |s| s.create_segment(&n).map(|_| ()));
        state.preplanning_nav.new_segment = r.then_some(n);
    }
    if let Some(mut d) = state.preplanning_nav.new_device.clone() {
        let offered = state
            .session()
            .map(|s| pl::part_definitions(&s.doc, d.parent))
            .unwrap_or_default();
        ui.label(format!("{}: {}", i.tr("Part number"), d.part.0));
        definition_choice(state, ui, i, &offered, &mut d.definition);
        let r = answer(state, buttons(ui), |s| s.create_device(&d).map(|_| ()));
        state.preplanning_nav.new_device = r.then_some(d);
    }
    if let Some((ids, mut description)) = state.preplanning_nav.new_macro.clone() {
        ui.strong(i.tr("Create pre-planning macro"));
        let l = ui.label(i.tr("Description"));
        ui.add(crate::widgets::multiline(&mut description).desired_rows(2))
            .labelled_by(l.id);
        let mut left = false;
        let r = answer(state, buttons(ui), |s| {
            left = !s.save_segments_as_macro(&ids, &description)?;
            Ok(())
        });
        state.preplanning_nav.new_macro = (r || left).then_some((ids, description));
    }
    if let Some((parent, file, description)) = state.preplanning_nav.macro_file.clone() {
        ui.strong(i.tr("Insert pre-planning macro"));
        ui.label(file.display().to_string());
        if !description.is_empty() {
            ui.label(&description);
        }
        let r = answer(state, buttons(ui), |s| {
            s.insert_preplanning_macro(parent, &file).map(|_| ())
        });
        state.preplanning_nav.macro_file = r.then_some((parent, file, description));
    }
}

/// Runs `ok` when it was answered; whether the question stays.
fn answer(
    state: &mut AppState,
    answered: Option<bool>,
    ok: impl FnOnce(&mut AppState) -> Result<(), String>,
) -> bool {
    match answered {
        Some(true) => match ok(state) {
            Ok(()) => false,
            Err(e) => {
                state.status = e;
                true
            }
        },
        Some(false) => false,
        None => true,
    }
}

pub(crate) fn definition_choice(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    offered: &[String],
    chosen: &mut String,
) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Segment definition"));
        egui::ComboBox::from_id_salt("segment_definition")
            .selected_text(state.definition_title(chosen))
            .show_ui(ui, |ui| {
                for d in offered {
                    let title = state.definition_title(d);
                    ui.selectable_value(chosen, d.clone(), title)
                        .on_hover_text(d);
                }
            })
            .response
            .labelled_by(l.id);
    });
}

/// The windows the navigator opens: the part chooser and the tree view dialog.
pub fn windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    if let Some((parent, ed)) = state.preplanning_nav.part.take() {
        let mut ed = Some(ed);
        let chosen = crate::parts_editor::choose_part(state, ctx, &i, "preplanning_part", &mut ed);
        state.preplanning_nav.part = ed.map(|ed| (parent, ed));
        if let Some((number, variant)) = chosen
            && let Err(e) = state.ask_new_device(parent, &number, &variant)
        {
            state.status = e;
        }
    }
    if state.preplanning_nav.tree_view {
        let mut open = true;
        egui::Window::new(i.tr("Tree view"))
            .id(egui::Id::unique("preplanning_tree_view"))
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| {
                crate::settings_ui::settings_grid(state, ui, TREE_PAGE);
                if let Some(m) = &state.settings_ui.message {
                    ui.colored_label(ui.visuals().error_fg_color, i.tr(m));
                }
            });
        state.preplanning_nav.tree_view = open;
    }
}

/// What happened in the tree or the list while it was drawn.
#[derive(Default)]
struct Out {
    ask: Option<Ask>,
    click: Option<(ObjectId, egui::Modifiers)>,
    /// The rows in order, for Shift.
    order: Vec<ObjectId>,
    /// Something dropped on this segment (the project root included).
    dropped: Option<(ObjectId, Dropped)>,
    renamed: Option<(ObjectId, String, bool)>,
}

enum Dropped {
    Segments(Vec<ObjectId>, DropAs),
    Part(String, String),
    Templates(Vec<ObjectId>, bool),
}

/// Takes what is dropped on row `id`, a segment or the project.
fn drop_on(ui: &egui::Ui, r: &egui::Response, id: ObjectId, out: &mut Out) {
    let keys = ui.input(|inp| inp.modifiers);
    if let Some(d) = crate::widgets::dropped::<DraggedSegments>(r) {
        if !d.segments.is_empty() && !d.segments.contains(&id) {
            out.dropped = Some((id, Dropped::Segments(d.segments.clone(), DropAs::of(keys))));
        }
    } else if let Some(p) = crate::widgets::dropped::<DraggedPart>(r) {
        // PRE-017: a planning object of the part.
        out.dropped = Some((id, Dropped::Part(p.0.clone(), p.1.clone())));
    } else if let Some(t) =
        crate::widgets::dropped::<crate::segment_template_ui::DraggedTemplates>(r)
    {
        // PRE-030: a new segment, or with Ctrl+Shift the assignment to this one.
        let assign = keys.command && keys.shift;
        out.dropped = Some((id, Dropped::Templates(t.0.clone(), assign)));
    }
    let over = r.contains_pointer()
        && (egui::DragAndDrop::has_payload_of_type::<DraggedSegments>(ui.ctx())
            || egui::DragAndDrop::has_payload_of_type::<DraggedPart>(ui.ctx())
            || egui::DragAndDrop::has_payload_of_type::<
                crate::segment_template_ui::DraggedTemplates,
            >(ui.ctx()));
    if over {
        ui.painter().rect_stroke(
            r.rect,
            2.0,
            ui.visuals().selection.stroke,
            egui::StrokeKind::Outside,
        );
    }
}

struct TreeUi<'a> {
    state: &'a AppState,
    i: &'a I18n,
    doc: &'a Document,
    faulty: std::collections::BTreeSet<ObjectId>,
}

impl TreeUi<'_> {
    fn nodes(
        &self,
        ui: &mut egui::Ui,
        nodes: &[Node],
        rename: &mut Option<(ObjectId, String)>,
        out: &mut Out,
    ) {
        for n in nodes {
            if n.children.is_empty() {
                ui.horizontal(|ui| {
                    // As wide as the arrow of rows with children.
                    ui.add_space(ui.spacing().indent);
                    self.row(ui, n, rename, out);
                });
                continue;
            }
            let id = ui.make_persistent_id(("preplanning", n.id, n.kind == Kind::Unassigned));
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
                .show_header(ui, |ui| self.row(ui, n, rename, out))
                .body(|ui| self.nodes(ui, &n.children, rename, out));
        }
    }

    fn row(
        &self,
        ui: &mut egui::Ui,
        n: &Node,
        rename: &mut Option<(ObjectId, String)>,
        out: &mut Out,
    ) {
        icons(ui, self.i, self.doc, n);
        if self.faulty.contains(&n.id) && n.kind != Kind::Unassigned {
            badge(ui, icon::FAULT, self.i.tr("Check message"));
        }
        crate::nav_list::revision_badge(ui, self.doc, self.i, n.id);
        if n.kind == Kind::Segment
            && let Some((id, text)) = rename.as_mut()
            && *id == n.id
        {
            let r = ui.text_edit_singleline(text);
            crate::widgets::name_control(r.clone(), self.i.tr("Designation"));
            if r.lost_focus() {
                let keep = !ui.input(|inp| inp.key_pressed(egui::Key::Escape));
                out.renamed = Some((*id, text.clone(), keep));
            } else {
                r.request_focus();
            }
            return;
        }
        if n.kind == Kind::Unassigned {
            ui.label(&n.text);
            return;
        }
        let selected = &self.state.preplanning_nav.selected;
        let on = selected.contains(&n.id) && !matches!(n.kind, Kind::Document(_));
        let r = ui.add(egui::Button::selectable(on, &n.text).sense(egui::Sense::click_and_drag()));
        if !matches!(n.kind, Kind::Document(_)) {
            out.order.push(n.id);
        }
        let these = if on { selected.clone() } else { vec![n.id] };
        if r.clicked() {
            out.click = Some((n.id, ui.input(|inp| inp.modifiers)));
        }
        if r.double_clicked() {
            out.ask = Some(match &n.kind {
                Kind::Segment => Ask::Properties(n.id),
                Kind::Link => self
                    .doc
                    .get(n.id)
                    .and_then(sg::link_target)
                    .map_or(Ask::Select(n.id), Ask::Select),
                Kind::AutomaticLink => Ask::Select(n.id),
                Kind::Template(s) => Ask::Properties(*s),
                Kind::Plc => self
                    .doc
                    .get(n.id)
                    .and_then(|o| segment_behind(self.doc, o))
                    .map_or(Ask::Select(n.id), Ask::Properties),
                Kind::Document(file) => Ask::Open(file.clone()),
                _ => Ask::GoToObject(n.id),
            });
        }
        if matches!(
            n.kind,
            Kind::Segment | Kind::Link | Kind::Plc | Kind::Template(_)
        ) {
            if r.drag_started() {
                let owner = match n.kind {
                    Kind::Template(s) => Some(s),
                    _ => None,
                };
                r.dnd_set_drag_payload(DraggedSegments {
                    segments: these
                        .iter()
                        .copied()
                        .filter(|id| {
                            self.doc
                                .get(*id)
                                .is_some_and(|o| [sg::CLASS, sg::LINK_CLASS].contains(&&*o.class))
                        })
                        .collect(),
                    items: items_of(self.doc, &these, owner),
                });
            }
            if r.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
        }
        if n.kind == Kind::Segment {
            drop_on(ui, &r, n.id, out);
        }
        r.context_menu(|ui| {
            menu(ui, self.i, self.state, n.id, &n.kind, &these, &mut out.ask);
        });
    }
}

const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "preplanning_list",
    class: sg::CLASS,
    titles: &[
        "Segment definition",
        "Designation",
        "Description",
        "Function designation",
        "Location designation",
    ],
};

/// The function definition template `t` stands for.
fn template_definition(
    t: &Object,
) -> Option<&'static seized_core::function_definitions::Definition> {
    seized_core::function_definitions::library().get(t.text(ft::DEFINITION_KEY))
}

/// The pre-planning navigator (PRE-011): tree or list, filtered.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let Some(root) = state.project.as_ref().map(|p| p.root) else {
        ui.weak(i.tr("No project is open."));
        return;
    };
    ui.horizontal_wrapped(|ui| {
        state.preplanning_nav.mode.bar(ui, &i);
        let parent = state.selected_segment().unwrap_or(root);
        if ui
            .add_enabled(state.can_edit(), egui::Button::new(i.tr("New segment…")))
            .clicked()
        {
            run(state, Ask::New(parent));
        }
        if ui.button(i.tr("Segment definitions…")).clicked()
            && let Err(e) = state.open_segment_definitions()
        {
            state.status = e;
        }
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Segments);
    questions(state, ui, &i, root);
    ui.separator();
    let mut out = Out::default();
    if state.preplanning_nav.mode.list {
        list(state, ui, &i, &mut out);
    } else {
        tree_ui(state, ui, &i, root, &mut out);
    }
    if let Some((id, keys)) = out.click {
        let nav = &mut state.preplanning_nav;
        crate::nav_commands::select(&mut nav.selected, &mut nav.anchor, id, keys, &out.order);
        state.preview_ids = state.preplanning_nav.selected.clone();
    }
    if let Some((id, text, keep)) = out.renamed {
        state.preplanning_nav.rename = None;
        if keep && let Err(e) = state.rename_segment(id, &text) {
            state.status = e;
        }
    }
    if let Some((parent, what)) = out.dropped {
        let r = match what {
            Dropped::Segments(ids, how) => state.drop_segments(parent, &ids, how),
            Dropped::Part(number, variant) => state.ask_new_device(parent, &number, &variant),
            Dropped::Templates(t, true) => {
                t.iter().try_for_each(|t| state.assign_template(parent, *t))
            }
            Dropped::Templates(t, false) => t
                .iter()
                .try_for_each(|t| state.segment_from_template(parent, *t).map(|_| ())),
        };
        if let Err(e) = r {
            state.status = e;
        }
    }
    if let Some(a) = out.ask {
        run(state, a);
    }
}

fn tree_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, root: ObjectId, out: &mut Out) {
    let mut rename = state.preplanning_nav.rename.take();
    if let (Some(b), Some(s)) = (Builder::new(state), state.session()) {
        let rows = b.rows(root);
        let project = s
            .doc
            .get(root)
            .map(|o| o.text("project_name").to_string())
            .unwrap_or_default();
        let t = TreeUi {
            state,
            i,
            doc: &s.doc,
            faulty: state.faulty_devices(),
        };
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            // The project: the place of the topmost segments.
            ui.horizontal(|ui| {
                badge(ui, icon::PROJECT, i.tr("Project"));
                let r = ui.selectable_label(false, project);
                drop_on(ui, &r, root, out);
                r.context_menu(|ui| {
                    project_menu(ui, i, state, root, &mut out.ask);
                });
            });
            t.nodes(ui, &rows, &mut rename, out);
        });
    }
    state.preplanning_nav.rename = rename;
}

/// The menu of the project's row.
fn project_menu(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    root: ObjectId,
    ask: &mut Option<Ask>,
) {
    let edit = state.can_edit();
    let copied = !state.preplanning_nav.clipboard.is_empty();
    for (enabled, label, a) in [
        (edit, "New segment…", Ask::New(root)),
        (edit && copied, "Paste", Ask::Paste(root)),
        (edit, "Import pre-planning data…", Ask::Import(root)),
        (edit, "Insert pre-planning macro…", Ask::InsertMacro(root)),
        (true, "Tree view…", Ask::TreeView),
    ] {
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr(label)))
            .clicked()
        {
            *ask = Some(a);
            ui.close();
        }
    }
}

/// The list (PRE-011): definition, designation, description and two identifiers, then the
/// configured properties; what users may change is typed in place.
fn list(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, out: &mut Out) {
    let mut edits: Vec<(ObjectId, String, String)> = Vec::new();
    let done = {
        let Some(s) = state.session() else { return };
        let doc = &s.doc;
        let mode = state.preplanning_nav.mode.clone();
        let rows: Vec<ObjectId> = sg::list_rows(doc, &|o| state.segment_passes(o))
            .into_iter()
            .filter(|id| mode.shows(*id))
            .collect();
        let syntax = state.completion().syntax.clone();
        let lang = &state.lang;
        let edit = state.can_edit();
        let selected = &state.preplanning_nav.selected;
        let done = LIST.show_cells(
            state,
            ui,
            i,
            &mode,
            &rows,
            |id| vec![id],
            |id, column| {
                let Some(o) = doc.get(id) else {
                    return String::new();
                };
                match column {
                    0 => state.definition_title(o.text(sg::DEFINITION_KEY)),
                    1 => o.text(sg::DESIGNATION_KEY).to_string(),
                    2 => match o.get(sg::DESCRIPTION_KEY) {
                        Some(Value::MlText(m)) => m.get(lang, lang).unwrap_or("").to_string(),
                        _ => String::new(),
                    },
                    3 => sg::complete(doc, o, Block::FunctionDesignation, &syntax),
                    _ => sg::complete(doc, o, Block::LocationDesignation, &syntax),
                }
            },
            |ui, id, cell, text| {
                let on = selected.contains(&id);
                let key = match cell {
                    Cell::Own(0) => {
                        let r = ui.selectable_label(on, text);
                        if r.clicked() {
                            out.click = Some((id, ui.input(|inp| inp.modifiers)));
                        }
                        if r.double_clicked() {
                            out.ask = Some(Ask::Properties(id));
                        }
                        r.context_menu(|ui| {
                            let these = if on { selected.clone() } else { vec![id] };
                            menu(ui, i, state, id, &Kind::Segment, &these, &mut out.ask);
                        });
                        return;
                    }
                    Cell::Own(1) => sg::DESIGNATION_KEY,
                    Cell::Own(2) => sg::DESCRIPTION_KEY,
                    Cell::Own(_) => {
                        ui.label(text);
                        return;
                    }
                    Cell::Property(key) => key,
                };
                let typed = s
                    .registry
                    .get(sg::CLASS, key)
                    .is_some_and(|p| !p.read_only && p.value_type.is_typed());
                if !(edit && typed) {
                    ui.label(text);
                    return;
                }
                if let Some(new) = crate::nav_list::typed_cell(ui, (id, key), &text) {
                    edits.push((id, key.to_string(), new));
                }
            },
        );
        out.order.clone_from(&done.shown);
        done
    };
    done.apply(state, &LIST, |s| &mut s.preplanning_nav.mode);
    for (id, key, text) in edits {
        if let Err(e) = state.set_segment_cell(id, &key, &text) {
            state.status = e;
        }
    }
}
