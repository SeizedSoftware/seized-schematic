//! Planning object data in the segment dialog (T7.27, ADR-0113; spec PRE-013…017): the
//! PLC tab with the pre-planning symbolic addresses, the documents and pages tab, the macro
//! tab with placeholder values, the function templates tab, and planning objects made from
//! parts.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::command::Change;
use seized_core::object::{Document, ObjectId};
use seized_core::planning as pl;
use seized_core::value::{MlText, Value};

use crate::i18n::I18n;
use crate::state::AppState;

/// One planned PLC row as edited (PRE-013); `id` none for a new row.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlcRow {
    pub id: Option<ObjectId>,
    /// 0 undefined, 1 input, 2 output.
    pub direction: i64,
    pub data_type: String,
    pub counter: bool,
    pub symbolic: String,
    pub address: String,
    pub function_text: String,
}

/// The planning object tabs as edited.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlanningEdit {
    pub plc: Vec<PlcRow>,
    /// Rows deleted, removed on OK.
    pub plc_deleted: Vec<ObjectId>,
    pub documents: Vec<pl::Document_>,
    pub pages: Vec<ObjectId>,
    pub macro_name: String,
    pub variant: String,
    /// Placeholder, variable and value, one per row (PRE-015).
    pub values: Vec<(String, String, String)>,
    /// The part number Find copies templates from (PRE-016).
    pub find: String,
}

/// The tabs of the segment dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SegTab {
    #[default]
    Segment,
    Plc,
    Documents,
    Macro,
    Templates,
}

impl AppState {
    /// The planning object tabs of segment `id` as stored.
    pub fn planning_edit(&self, id: ObjectId) -> PlanningEdit {
        let Some(s) = self.session() else {
            return PlanningEdit::default();
        };
        let Some(o) = s.doc.get(id) else {
            return PlanningEdit::default();
        };
        let lang = &self.lang;
        PlanningEdit {
            plc: pl::plc_rows(&s.doc, id)
                .into_iter()
                .map(|r| PlcRow {
                    id: Some(r.id),
                    direction: r
                        .get(pl::DIRECTION_KEY)
                        .and_then(Value::as_int)
                        .unwrap_or(0),
                    data_type: r.text(pl::DATA_TYPE_KEY).to_string(),
                    counter: matches!(r.get(pl::COUNTER_KEY), Some(Value::Bool(true))),
                    symbolic: r.text(pl::SYMBOLIC_COMPONENT_KEY).to_string(),
                    address: r.text(pl::ADDRESS_KEY).to_string(),
                    function_text: match r.get(pl::FUNCTION_TEXT_KEY) {
                        Some(Value::MlText(m)) => m.get(lang, lang).unwrap_or("").to_string(),
                        _ => String::new(),
                    },
                })
                .collect(),
            plc_deleted: Vec::new(),
            documents: pl::documents(o),
            pages: pl::pages(&s.doc, o),
            macro_name: o.text(pl::MACRO_KEY).to_string(),
            variant: o.text(pl::VARIANT_KEY).to_string(),
            values: pl::placeholder_values(o)
                .into_iter()
                .flat_map(|(p, vars)| vars.into_iter().map(move |(v, x)| (p.clone(), v, x)))
                .collect(),
            find: String::new(),
        }
    }

    /// The changes storing `e` on segment `id`.
    pub fn planning_changes(
        &self,
        doc: &Document,
        id: ObjectId,
        e: &PlanningEdit,
    ) -> Result<Vec<Change>, String> {
        let o = doc.get(id).ok_or("No such segment")?;
        let mut out = pl::delete_plc_rows(doc, &e.plc_deleted);
        let lang = self.lang.clone();
        let mut next = pl::plc_rows(doc, id)
            .into_iter()
            .filter(|r| !e.plc_deleted.contains(&r.id))
            .count() as i64;
        for r in &e.plc {
            let row = match r.id {
                Some(row) => row,
                None => {
                    // PRE-013: structure segments carry none.
                    let (row, change) = pl::new_plc_row(doc, id, None)?;
                    next += 1;
                    let Change::Insert(mut n) = change else {
                        unreachable!("new_plc_row inserts")
                    };
                    n.props
                        .insert_raw(pl::PLC_POSITION_KEY, 0, Value::Int(next));
                    out.push(Change::Insert(n));
                    row
                }
            };
            let current = doc.get(row);
            let mut set = |k: &str, v: Value| {
                if current.and_then(|c| c.get(k)) != Some(&v) {
                    out.push(Change::set(row, k, v));
                }
            };
            set(pl::DIRECTION_KEY, Value::Int(r.direction));
            set(pl::DATA_TYPE_KEY, Value::Text(r.data_type.trim().into()));
            set(pl::COUNTER_KEY, Value::Bool(r.counter));
            set(
                pl::SYMBOLIC_COMPONENT_KEY,
                Value::Text(r.symbolic.trim().into()),
            );
            set(pl::ADDRESS_KEY, Value::Text(r.address.trim().into()));
            set(
                pl::FUNCTION_TEXT_KEY,
                Value::MlText(MlText::single(lang.clone(), r.function_text.trim())),
            );
        }
        let docs: Vec<pl::Document_> = e
            .documents
            .iter()
            .filter(|d| !d.file.trim().is_empty())
            .cloned()
            .collect();
        if pl::documents(o) != docs {
            out.push(pl::set_documents(id, &docs));
        }
        if pl::pages(doc, o) != e.pages {
            out.push(pl::set_pages(id, &e.pages));
        }
        for (k, v) in [
            (pl::MACRO_KEY, &e.macro_name),
            (pl::VARIANT_KEY, &e.variant),
        ] {
            if o.text(k) != v.trim() {
                out.push(Change::set(id, k, Value::Text(v.trim().into())));
            }
        }
        let mut values: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (p, var, v) in &e.values {
            if p.trim().is_empty() || var.trim().is_empty() {
                continue;
            }
            values
                .entry(p.trim().to_string())
                .or_default()
                .insert(var.trim().to_string(), v.clone());
        }
        if pl::placeholder_values(o) != values {
            out.push(pl::set_placeholder_values(id, &values));
        }
        Ok(out)
    }

    /// New device (planning object) (PRE-017): a planning object holding part `number`
    /// `variant` below `parent`, of the first planning object definition allowed there;
    /// its tab opens.
    pub fn new_device_planning_object(
        &mut self,
        parent: ObjectId,
        number: &str,
        variant: &str,
    ) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let definition = pl::part_definitions(doc, parent)
            .into_iter()
            .next()
            .ok_or("No planning object can be placed here")?;
        // The part must be in the project to read its templates: copied from the database.
        let wanted = [(number.to_string(), variant.to_string())];
        let mut changes = match self.parts.as_ref() {
            Some(db) if seized_core::parts::find(doc, number, variant).is_none() => {
                seized_core::part_reference::store_parts(doc, &db.session.doc, &wanted)?
            }
            _ => Vec::new(),
        };
        let (id, made) = pl::new_from_part(doc, parent, &definition, number, number, variant)?;
        changes.extend(made);
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let label = self.i18n.tr("New device (planning object)").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        self.preplanning_nav.selected = Some(id);
        self.open_segment(id);
        Ok(id)
    }

    /// Find (PRE-016): part `number`'s templates copied to planning object `id`.
    pub fn find_templates(&mut self, id: ObjectId, number: &str) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let central = self.parts.as_ref().map(|p| &p.session.doc);
        let part = seized_core::parts::find(doc, number.trim(), "")
            .or_else(|| central.and_then(|c| seized_core::parts::find(c, number.trim(), "")))
            .ok_or_else(|| format!("Part {} is not in the parts database", number.trim()))?;
        // The templates read from wherever the part lies.
        let source = if doc.get(part.id).is_some() {
            doc
        } else {
            central.ok_or("no parts database is open")?
        };
        let changes = pl::copy_templates(source, id, part);
        let changes: Vec<Change> = changes;
        let label = self.i18n.tr("Find function templates").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }
}

/// Where a page is full of macros placed side by side, or in a column (PRE-025), mm: the
/// drawing area of the standard schematic frame.
const PAGE_FULL_X: f64 = 380.0;
const PAGE_FULL_Y: f64 = 260.0;

impl AppState {
    /// Place (PRE-020): planning object `seg`'s templates become linked functions, placed
    /// on `page` one per click.
    pub fn place_planning_object(
        &mut self,
        page: ObjectId,
        seg: ObjectId,
    ) -> Result<usize, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let root = p.root;
        let (ids, mut changes) =
            pl::functions_from_templates(&p.session.doc, root, seg, &self.completion())?;
        // PRE-038: device protection for functions placed for planning objects.
        if self.settings.bool(pl::DEVICE_PROTECTION_SETTING) {
            changes.extend(pl::protect_linked(&changes));
        }
        let label = self.i18n.tr("Place planning object").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        let n = ids.len();
        self.drop_functions(page, ids);
        Ok(n)
    }

    /// The macro file of planning object `o` (PRE-015): its macro as a path, else the window
    /// macro of that name in the macro folder.
    fn planning_macro(&self, o: &seized_core::object::Object) -> Option<std::path::PathBuf> {
        let name = o.text(pl::MACRO_KEY).trim();
        if name.is_empty() {
            return None;
        }
        let direct = std::path::PathBuf::from(name);
        if direct.is_file() {
            return Some(direct);
        }
        let path = seized_store::macro_file::path_of(
            &self.macros_dir,
            name,
            seized_core::macros::Kind::Window,
        );
        path.is_file().then_some(path)
    }

    /// Generate new page from macro (PRE-025): the macros of planning objects `ids` placed on
    /// new pages named from their structure identifiers, one per page, or with the setting
    /// several on one page, side by side (or in a column) until a page is full (PRE-038).
    /// The placed functions are linked to their object, the pages entered in its page list;
    /// with the protection settings on, the functions get device protection and the pages
    /// change protection. Returns the pages made.
    pub fn generate_pages_from_macros(
        &mut self,
        ids: &[ObjectId],
    ) -> Result<Vec<ObjectId>, String> {
        use seized_core::identifier::Block;
        let several = self.settings.bool(pl::SEVERAL_MACROS_SETTING);
        let below = several && self.settings.bool(pl::BELOW_SETTING);
        let margin = self.settings.dec(pl::MARGIN_SETTING);
        let spacing = self.settings.dec(pl::SPACING_SETTING);
        let protect_functions = self.settings.bool(pl::DEVICE_PROTECTION_SETTING);
        let syntax = self.completion().syntax.clone();
        let mut pages: Vec<ObjectId> = Vec::new();
        let mut current: Option<(ObjectId, f64)> = None;
        for id in ids {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let o = doc.get(*id).ok_or("No such segment")?.clone();
            let file = self.planning_macro(&o).ok_or_else(|| {
                format!(
                    "{} has no macro",
                    o.text(seized_core::segments::DESIGNATION_KEY)
                )
            })?;
            let letter = o
                .text(pl::VARIANT_KEY)
                .trim()
                .chars()
                .next()
                .or_else(|| {
                    seized_store::macro_file::variants(&file)
                        .ok()?
                        .first()
                        .map(|v| v.letter)
                })
                .ok_or_else(|| format!("{} holds no variant", file.display()))?;
            let function =
                seized_core::segments::complete(doc, &o, Block::FunctionDesignation, &syntax);
            let location =
                seized_core::segments::complete(doc, &o, Block::LocationDesignation, &syntax);
            // The cursor runs along X, or along Y in a column.
            let full = if below { PAGE_FULL_Y } else { PAGE_FULL_X };
            let (page, at) = match current {
                Some((page, at)) if several && at < full => (page, at),
                _ => {
                    let page = self.free_page(&function, &location)?;
                    pages.push(page);
                    (page, margin)
                }
            };
            let point = if below {
                seized_geom::Point::new(margin, at)
            } else {
                seized_geom::Point::new(at, 0.0)
            };
            let placed = self.unattended(|s| s.place_macro(&file, letter, page, point))?;
            let doc = &self.session().ok_or("no project is open")?.doc;
            let end = placed
                .iter()
                .filter_map(|e| doc.get(*e))
                .filter_map(seized_core::graphics::shape_of)
                .map(|s| {
                    let b = s.bounds();
                    if below { b.max.y } else { b.max.x }
                })
                .fold(at, f64::max);
            let mut changes: Vec<Change> = placed
                .iter()
                .filter(|e| {
                    doc.get(**e)
                        .is_some_and(|f| f.class == seized_core::function::CLASS)
                })
                .map(|e| pl::link(*e, *id))
                .collect();
            let mut assigned = pl::pages(doc, &o);
            if !assigned.contains(&page) {
                assigned.push(page);
                changes.push(pl::set_pages(*id, &assigned));
            }
            if protect_functions {
                changes.extend(pl::protect_linked(&changes));
            }
            let label = self.i18n.tr("Generate new page from macro").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit_system(&label, changes)
                .map_err(|e| e.to_string())?;
            current = Some((page, end + spacing));
        }
        // PRE-038: protected once all macros are on them, so a later macro still fits.
        if self.settings.bool(pl::PAGE_PROTECTION_SETTING) {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let changes: Vec<Change> = pages
                .iter()
                .filter_map(|p| doc.get(*p))
                .map(|p| {
                    seized_core::protection::set_source(
                        p,
                        seized_core::protection::Source::PrePlanning,
                        true,
                    )
                })
                .collect();
            let label = self.i18n.tr("Generate new page from macro").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit_system(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(pages)
    }

    /// A new schematic page of function designation `function` and location `location`,
    /// named by the next free number there.
    fn free_page(&mut self, function: &str, location: &str) -> Result<ObjectId, String> {
        let names: Vec<String> = self
            .session()
            .map(|s| {
                seized_core::page::pages(&s.doc, &self.page_structure)
                    .into_iter()
                    .map(|p| p.full_name(&self.page_structure))
                    .collect()
            })
            .unwrap_or_default();
        for n in 1.. {
            let name = n.to_string();
            if names.iter().any(|x| {
                x.ends_with(&format!("/{name}")) && x.contains(function) && x.contains(location)
            }) {
                continue;
            }
            if let Ok(id) = self.create_page(
                &name,
                seized_core::PageType::SchematicMultiLine,
                "",
                function,
                location,
            ) {
                return Ok(id);
            }
        }
        unreachable!("a free page name exists")
    }

    /// Assign (PRE-021): segment `seg` to the component selected on the page.
    pub fn assign_segment_to_selection(&mut self, seg: ObjectId) -> Result<(), String> {
        let target = match self
            .element_selection
            .ids
            .iter()
            .copied()
            .collect::<Vec<_>>()
            .as_slice()
        {
            [one] => *one,
            _ => return Err("Select one component on the page".into()),
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = pl::assign(doc, seg, target)?;
        // PRE-038: device protection, a read-only property, as a system change.
        let system = if self.settings.bool(pl::DEVICE_PROTECTION_SETTING) {
            pl::protect_linked(&changes)
        } else {
            Vec::new()
        };
        let page = doc
            .get(target)
            .and_then(|o| o.parent)
            .ok_or("The component lies on no page")?;
        let label = self.i18n.tr("Assign").to_string();
        self.commit_on_page_with(page, label, changes, system)
    }

    /// Split (PRE-021): the selected component's link removed.
    pub fn split_selection(&mut self) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let ids: Vec<ObjectId> = self
            .element_selection
            .ids
            .iter()
            .copied()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| pl::linked_segment(o).is_some())
            })
            .collect();
        let page = ids
            .first()
            .and_then(|id| doc.get(*id))
            .and_then(|o| o.parent)
            .ok_or("Select linked components")?;
        let changes = ids.into_iter().map(pl::split).collect();
        let label = self.i18n.tr("Split").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Create pre-planning macro (PRE-019): segment `seg` and its sub-structure into `path`.
    pub fn save_preplanning_macro(
        &mut self,
        seg: ObjectId,
        path: &std::path::Path,
        description: &str,
        overwrite: bool,
    ) -> Result<(), seized_store::preplanning_macro::SaveError> {
        let doc = &self
            .session()
            .ok_or_else(|| {
                seized_store::preplanning_macro::SaveError::Failed("no project is open".into())
            })?
            .doc;
        let objects = pl::subtree(doc, seg);
        seized_store::preplanning_macro::save(path, description, &objects, overwrite)
    }

    /// Insert pre-planning macro (PRE-019): the macro at `path` below segment `parent`.
    pub fn insert_preplanning_macro(
        &mut self,
        parent: ObjectId,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let (_, objects) = seized_store::preplanning_macro::read(path)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = pl::insert_subtree(doc, parent, &objects)?;
        let label = self.i18n.tr("Insert pre-planning macro").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }
}

/// The PLC tab (PRE-013).
pub fn plc_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, id: ObjectId, e: &mut PlanningEdit) {
    let doc = state.session().map(|s| s.doc.clone());
    let base = doc
        .as_ref()
        .and_then(|d| {
            let probe = d.get(id)?;
            let chain: String = seized_core::segments::chain(d, probe)
                .iter()
                .map(|s| s.text(pl::SEGMENT_SYMBOLIC_KEY).trim().to_string())
                .collect();
            Some(chain)
        })
        .unwrap_or_default();
    let mut remove = None;
    egui::ScrollArea::both().show(ui, |ui| {
        egui::Grid::new("segment_plc").striped(true).num_columns(8).show(ui, |ui| {
            for h in [
                "Direction",
                "Data type",
                "Counter",
                "Symbolic address (single component)",
                "Symbolic address (pre-planning)",
                "PLC address",
                "Function text",
                "",
            ] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (k, r) in e.plc.iter_mut().enumerate() {
                egui::ComboBox::from_id_salt(("plc_dir", k))
                    .selected_text(i.tr(["Undefined", "Input", "Output"][r.direction.clamp(0, 2) as usize]))
                    .show_ui(ui, |ui| {
                        for (n, l) in ["Undefined", "Input", "Output"].iter().enumerate() {
                            ui.selectable_value(&mut r.direction, n as i64, i.tr(l));
                        }
                    });
                ui.text_edit_singleline(&mut r.data_type);
                ui.add_enabled(r.direction == 1, egui::Checkbox::without_text(&mut r.counter));
                ui.text_edit_singleline(&mut r.symbolic);
                ui.label(format!("{base}{}", r.symbolic.trim()));
                ui.text_edit_singleline(&mut r.address);
                ui.text_edit_singleline(&mut r.function_text);
                if ui.button(i.tr("Delete")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    });
    if let Some(k) = remove {
        let r = e.plc.remove(k);
        e.plc_deleted.extend(r.id);
    }
    if ui.button(i.tr("New")).clicked() {
        // Defaults from the last row (PRE-013: copied from the selected row).
        let like = e.plc.last().cloned().unwrap_or_default();
        e.plc.push(PlcRow {
            id: None,
            direction: like.direction,
            data_type: like.data_type,
            counter: like.counter,
            ..Default::default()
        });
    }
}

/// The documents and pages tab (PRE-014).
pub fn documents_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, e: &mut PlanningEdit) {
    ui.strong(i.tr("Documents"));
    let mut remove = None;
    egui::Grid::new("segment_docs")
        .num_columns(3)
        .show(ui, |ui| {
            for (k, d) in e.documents.iter_mut().enumerate() {
                ui.text_edit_singleline(&mut d.file);
                ui.text_edit_singleline(&mut d.designation);
                if ui.button(i.tr("Delete")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = remove {
        e.documents.remove(k);
    }
    if ui.button(i.tr("New document")).clicked() {
        e.documents.push(pl::Document_::default());
    }
    ui.separator();
    ui.strong(i.tr("Pages"));
    let Some(s) = state.session() else { return };
    let pages = seized_core::page::pages(&s.doc, &state.page_structure);
    for p in pages {
        let mut on = e.pages.contains(&p.id());
        let label = format!(
            "{} {}",
            p.full_name(&state.page_structure),
            p.page_type().label()
        );
        if ui.checkbox(&mut on, label).changed() {
            if on {
                e.pages.push(p.id());
            } else {
                e.pages.retain(|x| *x != p.id());
            }
        }
    }
}

/// The macro tab (PRE-015): macro, variant and placeholder values.
pub fn macro_tab(ui: &mut egui::Ui, i: &I18n, e: &mut PlanningEdit) {
    egui::Grid::new("segment_macro")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Macro"));
            ui.text_edit_singleline(&mut e.macro_name).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Variant"));
            ui.text_edit_singleline(&mut e.variant).labelled_by(l.id);
            ui.end_row();
        });
    ui.separator();
    let mut remove = None;
    egui::Grid::new("segment_values")
        .striped(true)
        .num_columns(4)
        .show(ui, |ui| {
            for h in ["Placeholder object", "Variable", "Value", ""] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (k, (p, v, x)) in e.values.iter_mut().enumerate() {
                ui.text_edit_singleline(p);
                ui.text_edit_singleline(v);
                ui.text_edit_singleline(x);
                if ui.button(i.tr("Delete")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = remove {
        e.values.remove(k);
    }
    if ui.button(i.tr("New value")).clicked() {
        e.values.push(Default::default());
    }
}

/// The function templates tab (PRE-016): the part's, read-only, then its own; Find.
pub fn templates_tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    id: ObjectId,
    e: &mut PlanningEdit,
) {
    let lang = state.lang.clone();
    let rows: Vec<(String, bool)> = state
        .session()
        .and_then(|s| {
            let o = s.doc.get(id)?;
            Some(
                pl::templates(&s.doc, o)
                    .into_iter()
                    .map(|(t, from_part)| {
                        (seized_core::function_template::label(t, &lang), from_part)
                    })
                    .collect(),
            )
        })
        .unwrap_or_default();
    let parts: Vec<String> = state
        .session()
        .and_then(|s| s.doc.get(id).map(|o| pl::parts(&s.doc, o)))
        .unwrap_or_default()
        .into_iter()
        .map(|(n, v)| {
            if v.is_empty() {
                n
            } else {
                format!("{n} ({v})")
            }
        })
        .collect();
    ui.label(format!("{}: {}", i.tr("Parts"), parts.join(", ")));
    for (label, from_part) in rows {
        let suffix = if from_part {
            i.tr("(from the part)").to_string()
        } else {
            String::new()
        };
        ui.label(format!("{label} {suffix}"));
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Part number"));
        ui.text_edit_singleline(&mut e.find).labelled_by(l.id);
        if ui.button(i.tr("Find")).clicked() {
            let number = e.find.clone();
            if let Err(err) = state.find_templates(id, &number) {
                state.status = err;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::preplanning_ui::NewSegment;
    use crate::state::Dialog;
    use seized_core::segments::{self as sg, Basic};

    #[test]
    fn planning_object_data_from_the_app() {
        // PRE-013: HK1/HW2/MA9 with input I1 is HK1HW2MA9I1; PRE-014: two assigned pages
        // listed; PRE-017: a part makes a planning object holding it, its templates shown.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let structure = Basic::StructureSegment.builtin_name();
        let seg = |s: &mut AppState, parent, def: &str, d: &str, sym: &str| {
            let id = s
                .create_segment(&NewSegment {
                    parent,
                    definition: def.into(),
                    designation: d.into(),
                })
                .unwrap();
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit(
                    "sym",
                    vec![Change::set(
                        id,
                        pl::SEGMENT_SYMBOLIC_KEY,
                        Value::Text(sym.into()),
                    )],
                )
                .unwrap();
            id
        };
        let hk = seg(&mut s, None, &structure, "Heating", "HK1");
        let hw = seg(&mut s, Some(hk), &structure, "Water", "HW2");
        let ma = seg(
            &mut s,
            Some(hw),
            &Basic::PlanningObject.builtin_name(),
            "Pump",
            "MA9",
        );
        let p1 = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let p2 = s
            .create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_segment(ma);
        let Some(Dialog::Segment(mut d)) = s.dialog.take() else {
            panic!("the tab")
        };
        d.data.plc.push(PlcRow {
            direction: 1,
            data_type: "BOOL".into(),
            symbolic: "I1".into(),
            ..Default::default()
        });
        d.data.pages = vec![p1, p2];
        d.data
            .values
            .push(("Motor".into(), "P".into(), "11".into()));
        s.apply_segment(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        let rows = pl::plc_rows(doc, ma);
        assert_eq!(rows.len(), 1);
        assert_eq!(pl::symbolic_address(doc, rows[0]), "HK1HW2MA9I1");
        let o = doc.get(ma).unwrap();
        let text = pl::pages_text(doc, o, &s.page_structure);
        assert_eq!(text.matches(", ").count(), 1, "{text}");
        assert_eq!(pl::placeholder_values(o)["Motor"]["P"], "11");
        // A part from the parts database below the structure segment.
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (part, c) = seized_core::parts::new_part(&db.session.doc, db.root, "K.1", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let coil = seized_core::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == seized_core::function_definitions::ReportRole::Coil
                    && !d.general
                    && !d.deprecated
            })
            .unwrap()
            .key
            .clone();
        let (_, c) = seized_core::function_template::add(&db.session.doc, part, &coil).unwrap();
        db.session.commit("t", vec![c]).unwrap();
        let m = s.new_device_planning_object(hw, "K.1", "").unwrap();
        let doc = &s.session().unwrap().doc;
        let o = doc.get(m).unwrap();
        assert_eq!(sg::basic_of(doc, o), Some(Basic::PlanningObject));
        assert_eq!(pl::parts(doc, o), [("K.1".to_string(), String::new())]);
        assert_eq!(pl::templates(doc, o).len(), 1, "the part's template");
        assert!(
            matches!(s.dialog, Some(Dialog::Segment(_))),
            "its tab opens"
        );
        // Find on the pump: templates only.
        s.find_templates(ma, "K.1").unwrap();
        let doc = &s.session().unwrap().doc;
        let o = doc.get(ma).unwrap();
        assert!(pl::parts(doc, o).is_empty());
        assert_eq!(pl::templates(doc, o).len(), 1);
    }

    #[test]
    fn detailed_planning_from_planning_objects() {
        // PRE-020 acceptance: an object with two templates places two linked functions.
        // PRE-025 acceptance: three objects with macros, several per page: side by side on
        // one page. PRE-019: a pre-planning macro inserted elsewhere gives the same tree.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let structure = Basic::StructureSegment.builtin_name();
        let object = Basic::PlanningObject.builtin_name();
        let b = s
            .create_segment(&NewSegment {
                parent: None,
                definition: structure.clone(),
                designation: "B".into(),
            })
            .unwrap();
        // The starter fuse's exact definition, so placing finds its symbol (PRE-020).
        let coil = seized_core::project_symbols::find(&s.session().unwrap().doc, "IEC_Symbol", 14)
            .unwrap()
            .function
            .unwrap();
        let m = s
            .create_segment(&NewSegment {
                parent: Some(b),
                definition: object.clone(),
                designation: "M".into(),
            })
            .unwrap();
        for _ in 0..2 {
            let doc = &s.session().unwrap().doc;
            let (_, c) = seized_core::function_template::add(doc, m, &coil).unwrap();
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit("t", vec![c])
                .unwrap();
        }
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        assert_eq!(s.place_planning_object(page, m).unwrap(), 2);
        assert!(
            s.dialog.is_none(),
            "the coil symbol fits: no symbol selection"
        );
        for x in [60.0, 160.0] {
            s.pick_with(page, seized_geom::Point::new(x, 200.0), 1.0, false)
                .unwrap();
        }
        let doc = &s.session().unwrap().doc;
        let linked = pl::linked_functions(doc, m);
        assert_eq!(linked.len(), 2);
        assert!(
            linked
                .iter()
                .all(|f| doc.get(*f).unwrap().parent == Some(page)),
            "placed"
        );
        // A window macro of a 50 mm rectangle and a coil.
        let mut rect =
            seized_core::object::Object::new(seized_core::props::class::GRAPHICAL_ELEMENT);
        rect.props.insert_raw(
            seized_core::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(seized_geom::Shape::Rectangle {
                corner: seized_geom::Point::new(0.0, 0.0),
                width: 50.0,
                height: 30.0,
                angle: 0.0,
            }),
        );
        let file = seized_store::macro_file::path_of(
            &s.macros_dir,
            "Feeder",
            seized_core::macros::Kind::Window,
        );
        let v = seized_core::macros::Variant::new('A');
        seized_store::macro_file::save(
            &file,
            seized_store::macro_file::NewVariant {
                name: "Feeder",
                kind: seized_core::macros::Kind::Window,
                variant: &v,
                elements: vec![rect],
                dts: &seized_core::adoption::Snapshot::default(),
                page: None,
                preview: None,
            },
            false,
        )
        .unwrap();
        let mut objects = Vec::new();
        for n in 0..3 {
            let o = s
                .create_segment(&NewSegment {
                    parent: Some(b),
                    definition: object.clone(),
                    designation: format!("F{n}"),
                })
                .unwrap();
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit(
                    "macro",
                    vec![Change::set(o, pl::MACRO_KEY, Value::Text("Feeder".into()))],
                )
                .unwrap();
            objects.push(o);
        }
        s.settings
            .set(pl::SEVERAL_MACROS_SETTING, Value::Bool(true))
            .unwrap();
        let pages = s.generate_pages_from_macros(&objects).unwrap();
        assert_eq!(pages.len(), 1, "one page for all three");
        let doc = &s.session().unwrap().doc;
        let mut lefts: Vec<f64> = doc
            .children(pages[0])
            .filter(|o| o.class == seized_core::props::class::GRAPHICAL_ELEMENT)
            .filter_map(|o| seized_core::graphics::shape_of(o).map(|s| s.bounds().min.x))
            .collect();
        lefts.sort_by(f64::total_cmp);
        assert_eq!(lefts.len(), 3);
        assert!(
            lefts[1] >= lefts[0] + 50.0 && lefts[2] >= lefts[1] + 50.0,
            "side by side: {lefts:?}"
        );
        for o in &objects {
            assert_eq!(pl::pages(doc, doc.get(*o).unwrap()), [pages[0]]);
        }
        // One per page without the option; PRE-038 acceptance: with change protection on,
        // the generated pages refuse edits.
        s.settings
            .set(pl::SEVERAL_MACROS_SETTING, Value::Bool(false))
            .unwrap();
        s.settings
            .set(pl::PAGE_PROTECTION_SETTING, Value::Bool(true))
            .unwrap();
        let more = s.generate_pages_from_macros(&objects[..2]).unwrap();
        assert_eq!(more.len(), 2);
        let doc = &s.session().unwrap().doc;
        assert!(seized_core::protection::own(doc.get(more[0]).unwrap()));
        let element = doc.children(more[0]).next().unwrap().id;
        let err = s
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("delete", vec![Change::Remove(element)])
            .unwrap_err();
        assert!(err.to_string().contains("change-protected"), "{err}");
        // Pre-planning macro.
        let path = tmp.path().join("plant.sschppm");
        s.save_preplanning_macro(b, &path, "A plant", false)
            .unwrap();
        assert_eq!(
            s.save_preplanning_macro(b, &path, "A plant", false),
            Err(seized_store::preplanning_macro::SaveError::Exists)
        );
        let other = s
            .create_segment(&NewSegment {
                parent: None,
                definition: structure,
                designation: "C".into(),
            })
            .unwrap();
        s.insert_preplanning_macro(other, &path).unwrap();
        let doc = &s.session().unwrap().doc;
        let copy = seized_core::segments::children(doc, other);
        assert_eq!(copy.len(), 1);
        assert_eq!(
            seized_core::segments::children(doc, copy[0].id).len(),
            4,
            "M and F0…F2"
        );
    }
}
