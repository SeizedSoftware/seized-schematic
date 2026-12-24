//! The segment template navigator (T7.32, T14.22; ADR-0113; spec PRE-030…032): segment
//! templates by definition with their subordinate ones, pipe classes and substances below
//! "Other templates", as a tree or a list; the template dialog, which is the segment's on a
//! segment standing for the template; and the template commands at segments.

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::command::Change;
use seized_core::format::Choice;
use seized_core::identifier::Block;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::segment_template::{self as st, Kind, Template};
use seized_core::segments::{self as sg, Basic, Definition};
use seized_core::value::Value;
use seized_core::{planning as pl, planning_macro as pm};

use crate::i18n::I18n;
use crate::icons::{badge, ui as icons};
use crate::nav_commands::{Common, ListMode};
use crate::nav_list::Cell;
use crate::picker::FileKind;
use crate::segment_dialog_ui::{Over, Pick, SegmentDialog, Tab};
use crate::state::{AppState, Dialog};

/// Segment templates dragged from the navigator (PRE-030).
#[derive(Debug, Clone, PartialEq)]
pub struct DraggedTemplates(pub Vec<ObjectId>);

/// The navigator's state (PRE-031).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TemplateNav {
    pub selected: Vec<ObjectId>,
    anchor: Option<ObjectId>,
    pub mode: ListMode,
    /// The template renamed in its row, and the text typed.
    pub rename: Option<(ObjectId, String)>,
    /// What Copy took.
    pub clipboard: Vec<Template>,
    /// Segments whose templates are no longer listed by the one above, after an update:
    /// whether to remove them is asked.
    pub superfluous: Vec<ObjectId>,
}

/// What a segment dialog edits when it is about templates (PRE-030…032): their name,
/// description and subordinate templates; the rest is the stand-in segment's.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateHead {
    /// The templates edited: none for a new one, several for what they share.
    pub ids: Vec<ObjectId>,
    pub template: Template,
    /// The marked rows of the subordinate templates.
    pub marked: Vec<usize>,
}

impl TemplateHead {
    /// Several templates: only their common subordinate templates are edited.
    pub fn is_block(&self) -> bool {
        self.ids.len() > 1
    }
}

impl AppState {
    /// New segment template / pipe class / substance (PRE-031): the dialog on an empty one.
    pub fn new_template(&mut self, kind: Kind, definition: &str) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        if kind == Kind::Segment && sg::definition(doc, definition).is_none() {
            return Err("Choose a segment definition".into());
        }
        let name = st::free_name(doc, self.i18n.tr(kind.label()));
        let definition = if kind == Kind::Segment {
            definition
        } else {
            ""
        };
        self.open_template(Vec::new(), Template::new(kind, &name, definition))
    }

    /// The dialog on templates `ids`: all of one, the subordinate templates of several.
    pub fn edit_templates(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let first = ids.first().ok_or("Select a template")?;
        let o = doc.get(*first).ok_or("No such template")?;
        let mut t = st::read(doc, o);
        if ids.len() > 1 {
            let segments = |id: &ObjectId| {
                doc.get(*id)
                    .is_some_and(|o| st::kind(o) == Kind::Segment && o.class == st::CLASS)
            };
            if !ids.iter().all(segments) {
                return Err("Select segment templates".into());
            }
            t.children = st::common_children(doc, ids);
        }
        self.open_template(ids.to_vec(), t)
    }

    /// The segment dialog on a segment standing for `template`, so a template has every tab
    /// a segment of its definition has (PRE-030).
    fn open_template(&mut self, ids: Vec<ObjectId>, template: Template) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut d = SegmentDialog::on(doc, ObjectId::new());
        d.draft.apply(st::stand_in(d.id, &template));
        d.parts.rows = seized_core::part_reference::rows(d.draft.doc(), d.id);
        d.parts.selected = d.parts.rows.len();
        d.tab = Tab::Template;
        d.template = Some(TemplateHead {
            ids,
            template,
            marked: Vec::new(),
        });
        self.dialog = Some(Dialog::Segment(Box::new(d)));
        Ok(())
    }

    /// OK in the template dialog.
    pub(crate) fn apply_template(&mut self, d: &SegmentDialog) -> Result<(), String> {
        let head = d.template.as_ref().ok_or("No such template")?;
        let root = self.project_root()?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        if head.is_block() {
            let changes = st::set_common_children(doc, &head.ids, &head.template.children)?;
            return self.segment_system_step("Segment template", changes);
        }
        let mut t = head.template.clone();
        let stands = d.segment().ok_or("No such template")?;
        let data = st::from_segment(d.draft.doc(), stands, &t.name);
        (t.values, t.held) = (data.values, data.held);
        let own = |id: ObjectId| {
            id == d.id
                || d.draft
                    .doc()
                    .get(id)
                    .is_some_and(|o| o.parent == Some(d.id))
        };
        // Beside the template: parts stored in the project.
        let mut changes: Vec<Change> = d
            .draft
            .changes(doc)
            .into_iter()
            .filter(|c| !own(c.target()))
            .collect();
        match head.ids.first() {
            Some(id) => changes.extend(st::update(doc, *id, &t)?),
            None => {
                let (id, ch) = st::create(doc, root, &t)?;
                changes.extend(ch);
                self.template_nav.selected = vec![id];
            }
        }
        self.segment_system_step("Segment template", changes)
    }

    /// Rename (PRE-031): every reference follows.
    pub fn rename_template(&mut self, id: ObjectId, name: &str) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut t = st::read(doc, doc.get(id).ok_or("No such template")?);
        t.name = name.trim().into();
        let changes = st::update(doc, id, &t)?;
        self.segment_system_step("Rename", changes)
    }

    /// A cell of the list typed in place: the name, the description or a preset value.
    fn set_template_cell(&mut self, id: ObjectId, key: &str, text: &str) -> Result<(), String> {
        let (lang, fmt) = (self.lang.clone(), self.display_format());
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut t = st::read(doc, doc.get(id).ok_or("No such template")?);
        match key {
            st::NAME_KEY => t.name = text.trim().into(),
            st::DESCRIPTION_KEY => t.description.set(lang, text.trim()),
            _ => {
                let registry = seized_core::props::PropertyRegistry::shared();
                let def = registry.get(sg::CLASS, key).ok_or("No such property")?;
                match seized_core::props::parse_typed(def, text, t.values.get(key), &fmt)
                    .map_err(|e| e.to_string())?
                {
                    Some(v) => t.values.insert(key.into(), v),
                    None => t.values.remove(key),
                };
            }
        }
        let changes = st::update(doc, id, &t)?;
        self.segment_system_step("Segment template", changes)
    }

    /// Paste (PRE-031): copies of what was copied under free names, of definition
    /// `definition` when a node is given.
    pub fn paste_templates(&mut self, definition: Option<&str>) -> Result<Vec<ObjectId>, String> {
        let root = self.project_root()?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (ids, changes) = st::copy(doc, root, &self.template_nav.clipboard, definition)?;
        self.segment_system_step("Paste", changes)?;
        self.template_nav.selected.clone_from(&ids);
        Ok(ids)
    }

    fn copy_templates(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        self.template_nav.clipboard = st::exported(doc, ids);
        Ok(())
    }

    /// Templates dropped on the node of `definition` (PRE-030): unused ones change to it,
    /// with Ctrl copies do.
    pub fn drop_templates(
        &mut self,
        ids: &[ObjectId],
        definition: &str,
        copy: bool,
    ) -> Result<(), String> {
        let root = self.project_root()?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = if copy {
            st::copy(doc, root, &st::exported(doc, ids), Some(definition))?.1
        } else {
            st::change_definition(doc, ids, definition)?
        };
        self.segment_system_step("Change segment definition", changes)
    }

    /// Update placeholder data (PRE-031): the values templates `ids` took from their macros'
    /// value sets, taken again. Returns how many templates changed.
    pub fn update_template_placeholders(&mut self, ids: &[ObjectId]) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        let mut n = 0;
        for id in ids {
            let mut t = st::read(doc, doc.get(*id).ok_or("No such template")?);
            let text = |t: &Template, k: &str| {
                t.values
                    .get(k)
                    .and_then(Value::as_text)
                    .unwrap_or_default()
                    .to_string()
            };
            let name = text(&t, pl::MACRO_KEY);
            if name.is_empty() {
                continue;
            }
            let variant = text(&t, pl::VARIANT_KEY);
            if let Some(v) =
                crate::segment_tabs_ui::MacroData::read(self.macro_path(&name), &name, &variant)
                    .refreshed_values(&text(&t, pm::VALUES_KEY))?
            {
                t.values.insert(pm::VALUES_KEY.into(), Value::Text(v));
                changes.extend(st::update(doc, *id, &t)?);
                n += 1;
            }
        }
        self.segment_system_step("Update placeholder data", changes)?;
        Ok(n)
    }

    /// The segments selected on the open pre-planning or P&I page, by their placements, else
    /// the one selected in the pre-planning navigator: what Assign works on (PRE-030).
    fn segments_for_template(&self) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let mut out: Vec<ObjectId> = Vec::new();
        for o in self
            .element_selection
            .ids
            .iter()
            .filter_map(|id| doc.get(*id))
        {
            if let Some(s) = seized_core::segment_graphics::segment_of(o)
                && !out.contains(&s)
            {
                out.push(s);
            }
        }
        if out.is_empty() {
            out.extend(self.selected_segment());
        }
        out
    }

    /// A template dropped on the open page (PRE-030): a new segment with it, then placed.
    pub fn drop_template_on_page(&mut self, template: ObjectId) -> Result<(), String> {
        let page = self.selected_page.ok_or("Open the page to place on")?;
        if !self.is_segment_page(page) {
            return Err("Templates are placed on pre-planning and P&I diagram pages".into());
        }
        let root = self.project_root()?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let t = doc.get(template).ok_or("No such template")?;
        if st::kind(t) != Kind::Segment {
            return Err("Only segment templates are assigned to segments".into());
        }
        let definition = t.text(sg::DEFINITION_KEY).to_string();
        let parent = [
            seized_core::segment_graphics::page_segment(doc, page),
            self.selected_segment(),
            Some(root),
        ]
        .into_iter()
        .flatten()
        .find(|p| sg::insert_problem(doc, *p, &definition).is_none())
        .ok_or("Select the segment the new one goes below")?;
        let id = self.segment_from_template(parent, template)?;
        self.place_preplanned(
            &[seized_core::planning_place::Item {
                segment: id,
                part: None,
            }],
            None,
        )
    }

    pub fn delete_templates(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = st::delete(doc, ids)?;
        self.segment_system_step("Delete", changes)?;
        self.template_nav.selected.retain(|x| !ids.contains(x));
        Ok(())
    }

    pub fn duplicate_template(&mut self, id: ObjectId) -> Result<ObjectId, String> {
        let root = self.project_root()?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (copy, changes) = st::duplicate(doc, root, id)?;
        self.segment_system_step("Duplicate", changes)?;
        Ok(copy)
    }

    /// Assign (PRE-031): template `template` to segment `seg`.
    pub fn assign_template(&mut self, seg: ObjectId, template: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = st::assign(doc, seg, template)?;
        self.segment_system_step("Assign segment template", changes)
    }

    /// Remove segment template (PRE-030) from those of segments `ids` that have one.
    pub fn unassign_templates(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        self.templated_step("Remove segment template", ids, st::unassign)
    }

    /// Reset to segment template (PRE-030), those of segments `ids` that have one.
    pub fn reset_to_templates(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        self.templated_step("Reset to segment template", ids, st::reset)
    }

    fn templated_step(
        &mut self,
        label: &str,
        ids: &[ObjectId],
        of: fn(&Document, ObjectId) -> Result<Vec<Change>, String>,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        for id in ids {
            if doc
                .get(*id)
                .is_some_and(|o| !o.text(st::SEGMENT_KEY).is_empty())
            {
                changes.extend(of(doc, *id)?);
            }
        }
        self.segment_system_step(label, changes)
    }

    /// Update segments (PRE-031). Segments of subordinate templates the template no longer
    /// lists are asked about.
    pub fn update_template_segments(&mut self, templates: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut draft = seized_core::draft::Draft::new(doc);
        for t in templates {
            let changes = st::update_segments(draft.doc(), *t)?;
            draft.apply(changes);
        }
        let mut superfluous = Vec::new();
        for t in templates.iter().filter_map(|t| doc.get(*t)) {
            for n in st::nesting_differences(draft.doc(), Some(t.text(st::NAME_KEY))) {
                superfluous.extend(n.superfluous);
            }
        }
        self.segment_system_step("Update segments", draft.into_changes())?;
        self.template_nav.superfluous = superfluous;
        Ok(())
    }

    /// A segment dragged to the navigator (PRE-030): a new template of its data.
    pub fn template_from_segment(&mut self, seg: ObjectId) -> Result<ObjectId, String> {
        let root = self.project_root()?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc
            .get(seg)
            .filter(|o| o.class == sg::CLASS)
            .ok_or("Select a segment")?;
        let name = st::free_name(doc, o.text(sg::DESIGNATION_KEY));
        let t = st::from_segment(doc, o, &name);
        let (id, changes) = st::create(doc, root, &t)?;
        self.segment_system_step("New segment template", changes)?;
        Ok(id)
    }

    /// A template dragged into the tree (PRE-030): a new segment below `parent`, with its
    /// subordinate segments.
    pub fn segment_from_template(
        &mut self,
        parent: ObjectId,
        template: ObjectId,
    ) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let probe = doc.get(template).ok_or("No such template")?;
        let mut o = seized_core::object::Object::new(sg::CLASS);
        o.props.insert_raw(
            sg::DEFINITION_KEY,
            0,
            probe
                .get(sg::DEFINITION_KEY)
                .cloned()
                .unwrap_or(Value::Text(String::new())),
        );
        let designation = sg::new_counter(doc, &o);
        let (id, changes) = st::instantiate(doc, parent, template, &designation)?;
        self.segment_system_step("New segment", changes)?;
        Ok(id)
    }

    /// Export (PRE-031): templates `ids`, all without any, to an XML file asked for.
    pub fn export_segment_templates(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let ids: Vec<ObjectId> = if ids.is_empty() {
            st::templates(doc).into_iter().map(|o| o.id).collect()
        } else {
            ids.to_vec()
        };
        let text = seized_store::segment_xml::templates_to_xml(&st::exported(doc, &ids));
        let Some(file) =
            self.picker
                .save_file(&self.projects_dir, "segment_templates.xml", FileKind::Xml)
        else {
            return Ok(());
        };
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Import (PRE-031): the templates of an XML file asked for.
    pub fn import_segment_templates(&mut self) -> Result<(), String> {
        let Some(file) = self.picker.open_file(&self.projects_dir, FileKind::Xml) else {
            return Ok(());
        };
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let list = seized_store::segment_xml::templates_from_xml(&text)?;
        let root = self.project_root()?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = st::import(doc, root, list)?;
        self.segment_system_step("Import", changes)
    }
}

/// What a click in the navigator asks for.
enum Ask {
    New(Kind, String),
    Properties(Vec<ObjectId>),
    Rename(ObjectId),
    Copy(Vec<ObjectId>),
    Paste(Option<String>),
    Duplicate(Vec<ObjectId>),
    Delete(Vec<ObjectId>),
    Assign(ObjectId),
    CreateSegment(ObjectId),
    UpdateSegments(Vec<ObjectId>),
    UpdatePlaceholders(Vec<ObjectId>),
    ChangeDefinition(Vec<ObjectId>, String),
    Export(Vec<ObjectId>),
    Import,
    Common(Common),
}

/// What happened in the tree or the list while it was drawn.
#[derive(Default)]
struct Out {
    ask: Option<Ask>,
    click: Option<(ObjectId, egui::Modifiers)>,
    order: Vec<ObjectId>,
    /// Templates dropped on the node of a definition, copied with Ctrl.
    dropped: Option<(Vec<ObjectId>, String, bool)>,
    /// Segments dropped on the navigator make templates of their data.
    segments: Vec<ObjectId>,
    renamed: Option<(ObjectId, String, bool)>,
}

fn view(state: &mut AppState) -> (&mut ListMode, &mut Vec<ObjectId>) {
    let nav = &mut state.template_nav;
    (&mut nav.mode, &mut nav.selected)
}

fn run(state: &mut AppState, a: Ask) {
    let r = match a {
        Ask::New(k, definition) => state.new_template(k, &definition),
        Ask::Properties(ids) => state.edit_templates(&ids),
        Ask::Rename(id) => {
            let name = state
                .session()
                .and_then(|s| s.doc.get(id))
                .map(|o| o.text(st::NAME_KEY).to_string());
            state.template_nav.rename = name.map(|n| (id, n));
            state.template_nav.mode.list = false;
            Ok(())
        }
        Ask::Copy(ids) => state.copy_templates(&ids),
        Ask::Paste(definition) => state.paste_templates(definition.as_deref()).map(|_| ()),
        Ask::Duplicate(ids) => ids
            .iter()
            .try_for_each(|id| state.duplicate_template(*id).map(|_| ())),
        Ask::Delete(ids) => state.delete_templates(&ids),
        Ask::Assign(t) => {
            let segments = state.segments_for_template();
            if segments.is_empty() {
                Err("Select a segment on a pre-planning or P&I diagram page".into())
            } else {
                segments
                    .into_iter()
                    .try_for_each(|s| state.assign_template(s, t))
            }
        }
        Ask::CreateSegment(t) => match state.selected_segment() {
            Some(seg) => state.segment_from_template(seg, t).map(|_| ()),
            None => Err("Select a segment in the pre-planning navigator".into()),
        },
        Ask::UpdateSegments(ids) => state.update_template_segments(&ids),
        Ask::UpdatePlaceholders(ids) => state.update_template_placeholders(&ids).map(|_| ()),
        Ask::ChangeDefinition(ids, name) => state.drop_templates(&ids, &name, false),
        Ask::Export(ids) => state.export_segment_templates(&ids),
        Ask::Import => state.import_segment_templates(),
        Ask::Common(c) => {
            crate::nav_commands::run(state, c, Some(view));
            Ok(())
        }
    };
    if let Err(e) = r {
        state.status = e;
    }
}

fn entry(ui: &mut egui::Ui, i: &I18n, enabled: bool, label: &str) -> bool {
    let clicked = ui
        .add_enabled(enabled, egui::Button::new(i.tr(label)))
        .clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// The menu of templates `these`, opened at `id` (PRE-031).
fn menu(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    id: ObjectId,
    these: &[ObjectId],
    ask: &mut Option<Ask>,
) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let edit = state.can_edit();
    let all = || these.to_vec();
    let segments = these
        .iter()
        .filter_map(|id| doc.get(*id))
        .all(|o| st::kind(o) == Kind::Segment);
    if entry(ui, i, true, "Properties") {
        *ask = Some(Ask::Properties(all()));
    }
    if entry(ui, i, edit && these.len() == 1, "Rename") {
        *ask = Some(Ask::Rename(id));
    }
    ui.separator();
    if entry(ui, i, true, "Copy") {
        *ask = Some(Ask::Copy(all()));
    }
    if entry(
        ui,
        i,
        edit && !state.template_nav.clipboard.is_empty(),
        "Paste",
    ) {
        *ask = Some(Ask::Paste(None));
    }
    if entry(ui, i, edit, "Duplicate") {
        *ask = Some(Ask::Duplicate(all()));
    }
    if entry(ui, i, edit, "Delete") {
        *ask = Some(Ask::Delete(all()));
    }
    if entry(ui, i, true, "Export") {
        *ask = Some(Ask::Export(all()));
    }
    if segments {
        ui.separator();
        if entry(ui, i, edit && these.len() == 1, "Assign") {
            *ask = Some(Ask::Assign(id));
        }
        if entry(
            ui,
            i,
            edit && state.selected_segment().is_some(),
            "New segment below the selected segment",
        ) {
            *ask = Some(Ask::CreateSegment(id));
        }
        if entry(ui, i, edit, "Update segments") {
            *ask = Some(Ask::UpdateSegments(all()));
        }
        if entry(ui, i, edit, "Update placeholder data") {
            *ask = Some(Ask::UpdatePlaceholders(all()));
        }
        let basic = |name: &str| sg::definition(doc, name).map(|d| Definition::of(d).basic());
        let own = doc.get(id).map(|o| o.text(sg::DEFINITION_KEY));
        ui.add_enabled_ui(edit, |ui| {
            ui.menu_button(i.tr("Change segment definition"), |ui| {
                for d in sg::definitions(doc) {
                    let name = d.text(sg::NAME_KEY);
                    if Some(name) == own || basic(name) != own.and_then(basic) {
                        continue;
                    }
                    if ui.button(state.definition_title(name)).clicked() {
                        *ask = Some(Ask::ChangeDefinition(all(), name.to_string()));
                        ui.close();
                    }
                }
            });
        });
    }
    ui.separator();
    if let Some(c) = crate::nav_commands::menu(
        ui,
        i,
        these,
        crate::nav_commands::Rows::Other,
        Some(&state.template_nav.mode),
    ) {
        *ask = Some(Ask::Common(c));
    }
}

struct TreeUi<'a> {
    state: &'a AppState,
    i: &'a I18n,
    doc: &'a Document,
    /// The templates that pass the filter.
    shown: Vec<&'a Object>,
}

impl TreeUi<'_> {
    /// A template's row and those of its subordinate templates; `top`: it stands at its
    /// definition, not below another one.
    fn row(
        &self,
        ui: &mut egui::Ui,
        o: &Object,
        path: &mut Vec<ObjectId>,
        rename: &mut Option<(ObjectId, String)>,
        out: &mut Out,
    ) {
        let children = st::children_names(o);
        let mut show = |ui: &mut egui::Ui| self.template(ui, o, path.is_empty(), rename, out);
        if children.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(ui.spacing().indent);
                show(ui);
            });
            return;
        }
        let id = ui.make_persistent_id(("template", &*path, o.id));
        let header =
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
                .show_header(ui, show);
        path.push(o.id);
        header.body(|ui| {
            for c in children.iter().filter_map(|n| st::find(self.doc, n)) {
                if !path.contains(&c.id) {
                    self.row(ui, c, path, rename, out);
                }
            }
        });
        path.pop();
    }

    fn template(
        &self,
        ui: &mut egui::Ui,
        o: &Object,
        top: bool,
        rename: &mut Option<(ObjectId, String)>,
        out: &mut Out,
    ) {
        let i = self.i;
        let (icon, tip) = match st::kind(o) {
            Kind::PipeClass => (icons::SEGMENT_PIPE_CLASS, "Pipe class"),
            Kind::Substance => (icons::SEGMENT_SUBSTANCE, "Substance"),
            Kind::Segment if st::children_names(o).is_empty() => {
                (icons::FAVORITE, "Segment template")
            }
            Kind::Segment => (
                icons::SEGMENT_PLACED_SEVERAL,
                "Segment template with subordinate templates",
            ),
        };
        badge(ui, icon, i.tr(tip));
        if top
            && let Some((id, text)) = rename.as_mut()
            && *id == o.id
        {
            let r = ui.text_edit_singleline(text);
            crate::widgets::name_control(r.clone(), i.tr("Identifying name"));
            if r.lost_focus() {
                let keep = !ui.input(|inp| inp.key_pressed(egui::Key::Escape));
                out.renamed = Some((*id, text.clone(), keep));
            } else {
                r.request_focus();
            }
            return;
        }
        let selected = &self.state.template_nav.selected;
        let on = selected.contains(&o.id);
        let name = o.text(st::NAME_KEY);
        let description = st::description(o);
        let text = match description.get(&self.state.lang, &self.state.lang) {
            Some(d) if !d.is_empty() => format!("{name} - {d}"),
            _ => name.to_string(),
        };
        let r = ui.add(egui::Button::selectable(on, text).sense(egui::Sense::click_and_drag()));
        if top {
            out.order.push(o.id);
        }
        let these = if on { selected.clone() } else { vec![o.id] };
        if r.clicked() {
            out.click = Some((o.id, ui.input(|inp| inp.modifiers)));
        }
        if r.double_clicked() {
            out.ask = Some(Ask::Properties(vec![o.id]));
        }
        if st::kind(o) == Kind::Segment {
            if r.drag_started() {
                r.dnd_set_drag_payload(DraggedTemplates(these.clone()));
            }
            if r.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
        }
        r.context_menu(|ui| menu(ui, i, self.state, o.id, &these, &mut out.ask));
    }

    /// A definition with its templates.
    fn definition(
        &self,
        ui: &mut egui::Ui,
        d: &Definition,
        rename: &mut Option<(ObjectId, String)>,
        out: &mut Out,
    ) {
        let i = self.i;
        let mine: Vec<&&Object> = self
            .shown
            .iter()
            .filter(|o| st::kind(o) == Kind::Segment && o.text(sg::DEFINITION_KEY) == d.name)
            .collect();
        let id = ui.make_persistent_id(("template definition", &d.name));
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
            .show_header(ui, |ui| {
                crate::segment_icon::show(ui, i, d);
                let title = self.state.definition_title(&d.name);
                let r = ui.selectable_label(false, title).on_hover_text(&d.name);
                if let Some(t) = crate::widgets::dropped::<DraggedTemplates>(&r) {
                    let copy = ui.input(|inp| inp.modifiers.command);
                    out.dropped = Some((t.0.clone(), d.name.clone(), copy));
                }
                take_segments(&r, out);
                r.context_menu(|ui| {
                    let edit = self.state.can_edit();
                    if entry(ui, i, edit, "New segment template") {
                        out.ask = Some(Ask::New(Kind::Segment, d.name.clone()));
                    }
                    if entry(ui, i, !mine.is_empty(), "Copy") {
                        out.ask = Some(Ask::Copy(mine.iter().map(|o| o.id).collect()));
                    }
                    let held = !self.state.template_nav.clipboard.is_empty();
                    if entry(ui, i, edit && held, "Paste") {
                        out.ask = Some(Ask::Paste(Some(d.name.clone())));
                    }
                });
            })
            .body(|ui| {
                for o in &mine {
                    self.row(ui, o, &mut Vec::new(), rename, out);
                }
            });
    }

    fn others(
        &self,
        ui: &mut egui::Ui,
        kind: Kind,
        rename: &mut Option<(ObjectId, String)>,
        out: &mut Out,
    ) {
        let i = self.i;
        let (title, new) = match kind {
            Kind::PipeClass => ("Pipe classes", "New pipe class"),
            _ => ("Substances", "New substance"),
        };
        egui::CollapsingHeader::new(i.tr(title))
            .id_salt(("other templates", kind))
            .default_open(true)
            .show(ui, |ui| {
                for o in self.shown.iter().filter(|o| st::kind(o) == kind) {
                    self.row(ui, o, &mut Vec::new(), rename, out);
                }
            })
            .header_response
            .context_menu(|ui| {
                if entry(ui, i, self.state.can_edit(), new) {
                    out.ask = Some(Ask::New(kind, String::new()));
                }
            });
    }

    fn show(
        &self,
        ui: &mut egui::Ui,
        project: &str,
        rename: &mut Option<(ObjectId, String)>,
        out: &mut Out,
    ) {
        let i = self.i;
        let definitions: Vec<Definition> = sg::definitions(self.doc)
            .into_iter()
            .map(Definition::of)
            .collect();
        ui.horizontal(|ui| {
            badge(ui, icons::PROJECT, i.tr("Project"));
            let r = ui.selectable_label(false, project);
            take_segments(&r, out);
            r.context_menu(|ui| {
                if entry(ui, i, self.state.can_edit(), "Import") {
                    out.ask = Some(Ask::Import);
                }
                if entry(ui, i, true, "Export") {
                    out.ask = Some(Ask::Export(Vec::new()));
                }
            });
        });
        for b in Basic::ALL {
            if matches!(b, Basic::PipeClass | Basic::Substance) {
                continue;
            }
            egui::CollapsingHeader::new(i.tr(b.name()))
                .id_salt(("template kind", b.name()))
                .default_open(true)
                .show(ui, |ui| {
                    for d in definitions.iter().filter(|d| d.basic() == *b) {
                        self.definition(ui, d, rename, out);
                    }
                });
        }
        egui::CollapsingHeader::new(i.tr("Other templates"))
            .id_salt("other_templates")
            .default_open(true)
            .show(ui, |ui| {
                for k in [Kind::PipeClass, Kind::Substance] {
                    self.others(ui, k, rename, out);
                }
            });
    }
}

/// Segments of the pre-planning navigator dropped on row `r`.
fn take_segments(r: &egui::Response, out: &mut Out) {
    if let Some(d) = crate::widgets::dropped::<crate::segment_nav_ui::DraggedSegments>(r) {
        out.segments.clone_from(&d.segments);
    }
}

const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "segment_template_list",
    class: sg::CLASS,
    titles: &[
        "Template name",
        "Template description",
        "Segment definition",
        "Designation",
        "Description",
        "Function designation",
        "Location designation",
    ],
};

/// The list (PRE-031): the template, then what it presets; typed in place.
fn list(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, out: &mut Out) {
    let mut edits: Vec<(ObjectId, String, String)> = Vec::new();
    let done = {
        let Some(s) = state.session() else { return };
        let mode = state.template_nav.mode.clone();
        let rows: Vec<ObjectId> = shown(state, &s.doc)
            .into_iter()
            .map(|o| o.id)
            .filter(|id| mode.shows(*id))
            .collect();
        let edit = state.can_edit();
        let selected = &state.template_nav.selected;
        let fmt = state.display_format();
        let key_of = |column: usize| match column {
            0 => st::NAME_KEY,
            1 => st::DESCRIPTION_KEY,
            2 => sg::DEFINITION_KEY,
            3 => sg::DESIGNATION_KEY,
            4 => sg::DESCRIPTION_KEY,
            5 => sg::component_key(Block::FunctionDesignation),
            _ => sg::component_key(Block::LocationDesignation),
        };
        let done = LIST.show_cells(
            state,
            ui,
            i,
            &mode,
            &rows,
            |id| vec![id],
            |id, column| {
                let Some(o) = s.doc.get(id) else {
                    return String::new();
                };
                match column {
                    2 if st::kind(o) != Kind::Segment => i.tr(st::kind(o).label()).to_string(),
                    2 => state.definition_title(o.text(sg::DEFINITION_KEY)),
                    0 | 1 => o
                        .get(key_of(column))
                        .map(|v| v.display(&fmt))
                        .unwrap_or_default(),
                    _ => st::values(o)
                        .get(key_of(column))
                        .map(|v| v.display(&fmt))
                        .unwrap_or_default(),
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
                            out.ask = Some(Ask::Properties(vec![id]));
                        }
                        r.context_menu(|ui| {
                            let these = if on { selected.clone() } else { vec![id] };
                            menu(ui, i, state, id, &these, &mut out.ask);
                        });
                        return;
                    }
                    Cell::Own(n) => key_of(n),
                    Cell::Property(key) => key,
                };
                let segment = s.doc.get(id).is_some_and(|o| st::kind(o) == Kind::Segment);
                let typed = key == st::DESCRIPTION_KEY
                    || segment
                        && st::templatable(key)
                        && s.registry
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
    done.apply(state, &LIST, |s| &mut s.template_nav.mode);
    for (id, key, text) in edits {
        if let Err(e) = state.set_template_cell(id, &key, &text) {
            state.status = e;
        }
    }
}

/// The templates that pass the navigator's filter, tested as the segments they make.
fn shown<'a>(state: &AppState, doc: &'a Document) -> Vec<&'a Object> {
    st::templates(doc)
        .into_iter()
        .filter(|o| state.nav_passes(crate::filter_ui::NavList::Templates, &st::tested(doc, o)))
        .collect()
}

/// The navigator panel (PRE-031): the tree of definitions and templates, or the list.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let Some(root) = state.project.as_ref().map(|p| p.root) else {
        ui.weak(i.tr("No project is open."));
        return;
    };
    let edit = state.can_edit();
    let mut ask = None;
    ui.horizontal_wrapped(|ui| {
        state.template_nav.mode.bar(ui, &i);
        if ui
            .add_enabled(edit, egui::Button::new(i.tr("Import…")))
            .clicked()
        {
            ask = Some(Ask::Import);
        }
        let selected = state.template_nav.selected.clone();
        if ui
            .button(i.tr("Export…"))
            .on_hover_text(i.tr("The selected templates, all without a selection"))
            .clicked()
        {
            ask = Some(Ask::Export(selected));
        }
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Templates);
    ui.separator();
    let mut out = Out {
        ask,
        ..Out::default()
    };
    if state.template_nav.mode.list {
        list(state, ui, &i, &mut out);
    } else {
        let mut rename = state.template_nav.rename.take();
        if let Some(s) = state.session() {
            let tree = TreeUi {
                state,
                i: &i,
                doc: &s.doc,
                shown: shown(state, &s.doc),
            };
            let project = s.doc.get(root).map(|o| o.text("project_name").to_string());
            egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                tree.show(ui, &project.unwrap_or_default(), &mut rename, &mut out);
            });
        }
        state.template_nav.rename = rename;
    }
    if let Some((id, keys)) = out.click {
        let nav = &mut state.template_nav;
        crate::nav_commands::select(&mut nav.selected, &mut nav.anchor, id, keys, &out.order);
    }
    let mut results = Vec::new();
    if let Some((id, name, keep)) = out.renamed {
        state.template_nav.rename = None;
        if keep {
            results.push(state.rename_template(id, &name));
        }
    }
    if let Some((ids, definition, copy)) = out.dropped {
        results.push(state.drop_templates(&ids, &definition, copy));
    }
    for id in out.segments {
        results.push(state.template_from_segment(id).map(|_| ()));
    }
    if let Some(e) = results.into_iter().find_map(Result::err) {
        state.status = e;
    }
    if let Some(a) = out.ask {
        run(state, a);
    }
}

/// The question about the segments of removed subordinate templates (PRE-030).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        state.template_nav.superfluous.clear();
        return;
    };
    let names: Vec<String> = state
        .template_nav
        .superfluous
        .iter()
        .filter_map(|id| doc.get(*id))
        .map(|o| sg::full_designation(doc, o))
        .collect();
    if names.is_empty() {
        return;
    }
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Update segments"))
        .id(egui::Id::unique("template_superfluous"))
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(i.tr(
                "The templates no longer list the subordinate templates of these segments. \
                 Delete the segments?",
            ));
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    for n in &names {
                        ui.label(n);
                    }
                });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Delete")).clicked() {
                    answer = Some(true);
                }
                if ui.button(i.tr("Keep")).clicked() {
                    answer = Some(false);
                }
            });
        });
    let Some(delete) = answer else { return };
    let ids = std::mem::take(&mut state.template_nav.superfluous);
    if delete && let Err(e) = state.delete_segments(&ids) {
        state.status = e;
    }
}

/// The template's own tab (PRE-031): name, description, subordinate templates; for pipe
/// classes and substances their properties too (PRE-032).
pub(crate) fn template_tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SegmentDialog,
) {
    let Some(mut head) = d.template.take() else {
        return;
    };
    if head.is_block() {
        ui.label(i.tr("Subordinate templates the selected templates share"));
    } else {
        egui::Grid::new("template_head")
            .num_columns(2)
            .show(ui, |ui| {
                let l = ui.label(i.tr("Identifying name"));
                ui.text_edit_singleline(&mut head.template.name)
                    .labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("Template description"));
                let lang = &state.lang;
                let mut text = head
                    .template
                    .description
                    .get(lang, lang)
                    .unwrap_or("")
                    .to_string();
                if ui
                    .text_edit_singleline(&mut text)
                    .labelled_by(l.id)
                    .changed()
                {
                    head.template.description.set(lang.clone(), text);
                }
                ui.end_row();
                if head.template.kind == Kind::Segment {
                    ui.label(i.tr("Segment definition"));
                    ui.label(state.definition_title(&head.template.definition));
                    ui.end_row();
                }
            });
    }
    if head.template.kind == Kind::Segment {
        ui.separator();
        children(state, ui, i, d, &mut head);
    }
    let kind = head.template.kind;
    d.template = Some(head);
    if kind != Kind::Segment {
        let own: &[&str] = if kind == Kind::PipeClass {
            &[st::NOMINAL_PRESSURE_KEY, st::MATERIAL_KEY, st::STANDARD_KEY]
        } else {
            &[]
        };
        crate::segment_dialog_ui::other_template_properties(state, ui, i, d, own);
    }
}

/// The table of subordinate templates (PRE-030): their order is that of the segments made.
fn children(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SegmentDialog,
    head: &mut TemplateHead,
) {
    let list = &mut head.template.children;
    let marked = &mut head.marked;
    marked.retain(|n| *n < list.len());
    marked.sort_unstable();
    ui.strong(i.tr("Subordinate segment templates"));
    ui.horizontal(|ui| {
        let mut button =
            |on: bool, label: &str| ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked();
        if button(true, "New…") {
            d.over = Some(Over::Children(Vec::new(), Default::default()));
        }
        if button(!marked.is_empty(), "Delete") {
            for n in marked.drain(..).rev() {
                list.remove(n);
            }
        }
        let first = marked.first().copied();
        let last = marked.last().copied();
        if button(first.is_some_and(|n| n > 0), "Up") {
            for n in marked.iter_mut() {
                list.swap(*n, *n - 1);
                *n -= 1;
            }
        }
        if button(last.is_some_and(|n| n + 1 < list.len()), "Down") {
            for n in marked.iter_mut().rev() {
                list.swap(*n, *n + 1);
                *n += 1;
            }
        }
    });
    let doc = d.draft.doc();
    egui::ScrollArea::vertical()
        .id_salt("template_children")
        .auto_shrink(false)
        .show(ui, |ui| {
            egui::Grid::new("template_children")
                .num_columns(3)
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Row", "Name", "Description"] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (n, name) in list.iter().enumerate() {
                        let on = marked.contains(&n);
                        if ui.selectable_label(on, (n + 1).to_string()).clicked() {
                            let several = ui.input(|inp| inp.modifiers.command);
                            match (several, on) {
                                (true, true) => marked.retain(|x| *x != n),
                                (true, false) => marked.push(n),
                                _ => *marked = vec![n],
                            }
                        }
                        ui.label(name);
                        let text = st::find(doc, name).map(st::description).unwrap_or_default();
                        ui.label(text.get(&state.lang, &state.lang).unwrap_or(""));
                        ui.end_row();
                    }
                });
        });
}

/// Choosing subordinate templates (PRE-030): what the definitions allow below on the left,
/// what is taken on the right. `Some` when the window closes, with the names taken on OK.
pub(crate) fn children_window(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    d: &SegmentDialog,
    chosen: &mut Vec<String>,
    pick: &mut Pick,
) -> Option<Vec<String>> {
    let head = d.template.as_ref()?;
    let doc = d.draft.doc();
    let allowed: Vec<&Object> = st::templates(doc)
        .into_iter()
        .filter(|o| st::may_contain(doc, &head.template, &head.ids, o))
        .collect();
    let needle = pick.find.trim().to_lowercase();
    let text = |o: &Object| {
        let description = st::description(o);
        let d = description.get(&state.lang, &state.lang).unwrap_or("");
        (o.text(st::NAME_KEY).to_string(), d.to_string())
    };
    let found: Vec<(ObjectId, String, String)> = allowed
        .iter()
        .map(|o| (o.id, text(o)))
        .filter(|(_, (n, d))| {
            n.to_lowercase().contains(&needle) || d.to_lowercase().contains(&needle)
        })
        .map(|(id, (n, d))| (id, n, d))
        .collect();
    let order: Vec<ObjectId> = found.iter().map(|f| f.0).collect();
    let mut answer = None;
    egui::Window::new(i.tr("Subordinate segment templates"))
        .id(egui::Id::unique("template_children_choice"))
        .collapsible(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Find"));
                ui.text_edit_singleline(&mut pick.find).labelled_by(l.id);
            });
            ui.horizontal_top(|ui| {
                side(ui, "template_offered", |ui| {
                    for (id, name, description) in &found {
                        let on = pick.marked.ids.contains(id);
                        let r = ui.selectable_label(on, name).on_hover_text(description);
                        if r.clicked() {
                            let keys = ui.input(|inp| inp.modifiers);
                            let m = &mut pick.marked;
                            crate::nav_commands::select(
                                &mut m.ids,
                                &mut m.anchor,
                                *id,
                                keys,
                                &order,
                            );
                        }
                        if r.double_clicked() {
                            chosen.push(name.clone());
                        }
                    }
                });
                ui.vertical(|ui| {
                    let some = !pick.marked.ids.is_empty();
                    let take = egui::Button::new(i.tr("Move right"));
                    if ui.add_enabled(some, take).clicked() {
                        let ids = &pick.marked.ids;
                        chosen.extend(
                            allowed
                                .iter()
                                .filter(|o| ids.contains(&o.id))
                                .map(|o| o.text(st::NAME_KEY).to_string()),
                        );
                        pick.marked.ids.clear();
                    }
                });
                side(ui, "template_taken", |ui| {
                    let mut gone = None;
                    for (n, name) in chosen.iter().enumerate() {
                        let r = ui.button(format!("{name} ×"));
                        if r.on_hover_text(i.tr("Remove")).clicked() {
                            gone = Some(n);
                        }
                    }
                    if let Some(n) = gone {
                        chosen.remove(n);
                    }
                });
            });
            match crate::app::ok_cancel(ui, i, "OK") {
                Some(true) => answer = Some(std::mem::take(chosen)),
                Some(false) => answer = Some(Vec::new()),
                None => {}
            }
        });
    answer
}

/// One side of the chooser: a scrolling column of a fixed size.
fn side(ui: &mut egui::Ui, id: &str, rows: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui(egui::vec2(260.0, 300.0), |ui| {
        ui.group(|ui| {
            egui::ScrollArea::vertical()
                .id_salt(id)
                .auto_shrink(false)
                .show(ui, |ui| ui.vertical(rows));
        });
    });
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "data.segment_template_navigator",
            "Segment templates",
            "Open the segment template navigator: segment templates, pipe classes and substances",
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(
                &mut s.dock,
                &mut s.flyouts,
                crate::dock::Tab::SegmentTemplates,
            );
            Ok(())
        },
    );
    r.enabled_when("data.segment_template_navigator", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::segment_nav_ui::NewSegment;

    #[test]
    fn templates_from_the_app() {
        // PRE-030/031 through the app: a template from a segment, assigned to another with
        // its typed values parsed, refused deletion while used, and a nested segment made.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let doc = &s.session().unwrap().doc;
        let root = s.project.as_ref().unwrap().root;
        let ch = sg::ensure_builtin(doc, root);
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("defs", ch)
            .unwrap();
        let structure = sg::Basic::StructureSegment.builtin_name();
        let object = sg::Basic::PlanningObject.builtin_name();
        let area = s
            .create_segment(&NewSegment {
                parent: None,
                definition: structure,
                designation: "A".into(),
            })
            .unwrap();
        let m1 = s
            .create_segment(&NewSegment {
                parent: Some(area),
                definition: object.clone(),
                designation: "M1".into(),
            })
            .unwrap();
        s.new_template(Kind::Segment, &object).unwrap();
        let Some(Dialog::Segment(mut d)) = s.dialog.take() else {
            panic!("the template dialog");
        };
        d.template.as_mut().unwrap().template.name = "Drive".into();
        d.set_text("measurand", "Speed");
        s.apply_segment(&mut d).unwrap();
        let t = s.template_nav.selected[0];
        s.assign_template(m1, t).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(m1).unwrap().text("measurand"), "Speed");
        assert!(s.delete_templates(&[t]).is_err(), "used");
        let copy = s.template_from_segment(m1).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            st::values(doc.get(copy).unwrap()).get("measurand"),
            Some(&Value::Text("Speed".into()))
        );
        let made = s.segment_from_template(area, t).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(made).unwrap().text(st::SEGMENT_KEY), "Drive");
        s.unassign_templates(&[m1, made]).unwrap();
        s.delete_templates(&[t]).unwrap();
    }
}
