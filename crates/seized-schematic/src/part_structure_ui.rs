//! The parts editor's tabs for accessories, accessory lists and placements, and assembly and
//! module positions (T5.5; spec PART-022…025; ADR-0071). Each tab is one ordered table of
//! rows: New, Delete, Up, Down and Go to, the selected row's values edited in a property grid
//! beside it.

use seized_core::drilling as dr;
use seized_core::object::{Document, ObjectId};
use seized_core::part_structure::{self as ps, Rows};
use seized_core::parts;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::parts_editor::{PartsEditor, Sel, Tab};
use crate::property_panel::GridDoc;
use crate::state::AppState;

/// What one kind of table shows and where Go to leads.
struct Table {
    rows: Rows,
    /// The columns of the row list, by key.
    columns: &'static [&'static str],
    /// The key naming a part (with its variant key), a list or a placement: Go to targets.
    go: &'static [Go],
}

#[derive(Clone, Copy)]
enum Go {
    /// A part by number and variant, or an accessory list by that name.
    PartOrList(&'static str, &'static str),
    Placement(&'static str),
    Pattern(&'static str),
}

const ACCESSORIES: Table = Table {
    rows: ps::ACCESSORIES,
    columns: &[
        ps::ACC_REQUIRED_KEY,
        ps::ACC_PART_KEY,
        ps::ACC_VARIANT_KEY,
        ps::ACC_TYPE_KEY,
        ps::ACC_PLACEMENT_KEY,
    ],
    go: &[
        Go::PartOrList(ps::ACC_PART_KEY, ps::ACC_VARIANT_KEY),
        Go::Placement(ps::ACC_PLACEMENT_KEY),
    ],
};

const POSITIONS: Table = Table {
    rows: ps::POSITIONS,
    columns: &[
        ps::POS_PART_KEY,
        ps::POS_VARIANT_KEY,
        ps::POS_QUANTITY_KEY,
        ps::POS_ITEM_KEY,
        ps::POS_DT_KEY,
        ps::POS_DT_ID_KEY,
        ps::POS_LENGTH_KEY,
    ],
    go: &[Go::PartOrList(ps::POS_PART_KEY, ps::POS_VARIANT_KEY)],
};

const ENTRIES: Table = Table {
    rows: ps::ENTRIES,
    columns: &[
        ps::ENTRY_PART_KEY,
        ps::ENTRY_VARIANT_KEY,
        ps::ENTRY_PLACEMENT_KEY,
    ],
    go: &[
        Go::PartOrList(ps::ENTRY_PART_KEY, ps::ENTRY_VARIANT_KEY),
        Go::Placement(ps::ENTRY_PLACEMENT_KEY),
    ],
};

const PLACEMENT_ROWS: Table = Table {
    rows: ps::PLACEMENT_ROWS,
    columns: &[
        ps::PLACEMENT_VARIANT_KEY,
        "acc_item.base_point",
        ps::PLACEMENT_MOVABLE_KEY,
    ],
    go: &[],
};

/// PART-030: the use cases with their range and the main values; the rest in the row's
/// properties.
const SAFETY: Table = Table {
    rows: ps::SAFETY_VALUES,
    columns: &[
        ps::SAFETY_LEVEL_KEYS[0],
        ps::SAFETY_LEVEL_KEYS[1],
        ps::SAFETY_LEVEL_KEYS[2],
        ps::SAFETY_LEVEL_KEYS[3],
        ps::SAFETY_LEVEL_KEYS[4],
        ps::SAFETY_RANGE_KEYS[0],
        ps::SAFETY_RANGE_KEYS[1],
        ps::SAFETY_RANGE_KEYS[2],
        ps::SAFETY_TEXT_KEYS[0].0,
        ps::SAFETY_TEXT_KEYS[1].0,
        ps::SAFETY_DECIMAL_KEYS[0].0,
        ps::SAFETY_DECIMAL_KEYS[2].0,
    ],
    go: &[],
};

/// PART-031: the mechanics tables, every column shown.
const DOORS: Table = Table {
    rows: ps::DOORS,
    columns: &[
        ps::DOOR_KEYS[0].0,
        ps::DOOR_KEYS[1].0,
        ps::DOOR_KEYS[2].0,
        ps::DOOR_KEYS[3].0,
        ps::DOOR_KEYS[4].0,
    ],
    go: &[Go::PartOrList(ps::DOOR_KEYS[3].0, ps::DOOR_KEYS[4].0)],
};
const PANELS: Table = Table {
    rows: ps::PANELS,
    columns: &[
        ps::PANEL_KEYS[5].0,
        ps::PANEL_KEYS[6].0,
        ps::PANEL_KEYS[0].0,
        ps::PANEL_KEYS[1].0,
        ps::PANEL_KEYS[2].0,
        ps::PANEL_KEYS[3].0,
        ps::PANEL_KEYS[4].0,
    ],
    go: &[Go::PartOrList(ps::PANEL_KEYS[5].0, ps::PANEL_KEYS[6].0)],
};
const RAILS: Table = Table {
    rows: ps::RAILS,
    columns: &[
        ps::RAIL_KEYS[3].0,
        ps::RAIL_KEYS[4].0,
        ps::RAIL_KEYS[0].0,
        ps::RAIL_KEYS[1].0,
        ps::RAIL_KEYS[2].0,
        ps::RAIL_KEYS[5].0,
    ],
    go: &[Go::PartOrList(ps::RAIL_KEYS[3].0, ps::RAIL_KEYS[4].0)],
};
const KEEP_OUT: Table = Table {
    rows: ps::KEEP_OUT_AREAS,
    columns: &[
        ps::KEEP_OUT_KEYS[0].0,
        ps::KEEP_OUT_KEYS[1].0,
        ps::KEEP_OUT_KEYS[2].0,
        ps::KEEP_OUT_KEYS[3].0,
        ps::KEEP_OUT_KEYS[4].0,
        ps::KEEP_OUT_KEYS[5].0,
    ],
    go: &[],
};

/// PART-027: a variant's drilling patterns and a pattern's cut-outs.
const MANUFACTURING: Table = Table {
    rows: dr::REFS,
    columns: &[dr::REF_NAME_KEY, dr::REF_X_KEY, dr::REF_Y_KEY],
    go: &[Go::Pattern(dr::REF_NAME_KEY)],
};
const CUTOUTS: Table = Table {
    rows: dr::ITEMS,
    columns: &[
        dr::DRILL_TYPE_KEY,
        dr::SUBTYPE_KEY,
        dr::OUTLINE_KEY,
        dr::X_KEY,
        dr::Y_KEY,
        dr::ANGLE_KEY,
        dr::DIMENSION_KEYS[0],
        dr::DIMENSION_KEYS[1],
        dr::DIMENSION_KEYS[2],
        dr::SPACING_KEY,
        dr::END_SPACING_KEY,
        dr::EVERY_KEY,
        dr::ALWAYS_KEY,
    ],
    go: &[],
};

/// The table tab `tab` shows for record `record`, if it has one.
fn table(tab: Tab) -> Option<&'static Table> {
    match tab {
        Tab::Accessories => Some(&ACCESSORIES),
        Tab::Positions => Some(&POSITIONS),
        Tab::Entries => Some(&ENTRIES),
        Tab::Placement => Some(&PLACEMENT_ROWS),
        Tab::SafetyValues => Some(&SAFETY),
        Tab::Doors => Some(&DOORS),
        Tab::MountingPanels => Some(&PANELS),
        Tab::MountingRails => Some(&RAILS),
        Tab::KeepOutAreas => Some(&KEEP_OUT),
        Tab::Manufacturing => Some(&MANUFACTURING),
        Tab::Cutouts => Some(&CUTOUTS),
        _ => None,
    }
}

/// The record-specific tabs of record `o` (PART-004): Accessories for every part, Assembly
/// or Module for those with positions, Parts for an accessory list, Placement for a
/// placement.
pub fn tabs(doc: &Document, o: ObjectId) -> Vec<(Tab, &'static str)> {
    let Some(o) = doc.get(o) else {
        return Vec::new();
    };
    match o.class.as_str() {
        parts::CLASS => {
            let mut v = vec![(Tab::Accessories, "Accessories")];
            if ps::has_positions(o) {
                let module = o.get(parts::RECORD_TYPE_KEY).and_then(Value::as_int)
                    == Some(seized_core::format::Choice::code(parts::RecordType::Module));
                v.push((Tab::Positions, if module { "Module" } else { "Assembly" }));
            }
            v.push((Tab::SafetyValues, "Safety-related values"));
            v.push((Tab::Manufacturing, "Manufacturing"));
            // PART-031: by product group.
            for rows in ps::mechanics_tables(o) {
                v.push(match rows.class {
                    ps::DOOR_CLASS => (Tab::Doors, "Doors"),
                    ps::PANEL_CLASS => (Tab::MountingPanels, "Mounting panels"),
                    ps::RAIL_CLASS => (Tab::MountingRails, "Mounting rails"),
                    _ => (Tab::KeepOutAreas, "Locked areas"),
                });
            }
            v
        }
        ps::LIST_CLASS => vec![(Tab::Entries, "Parts")],
        ps::PLACEMENT_CLASS => vec![(Tab::Placement, "Placement")],
        dr::PATTERN_CLASS => vec![(Tab::Cutouts, "Cut-outs")],
        _ => Vec::new(),
    }
}

impl AppState {
    /// Commits `changes` to the parts database as one step.
    fn parts_step(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        let db = self.parts_database()?;
        db.session.commit(label, changes).map_err(|e| e.to_string())
    }

    /// A new row at the end of `rows` under `parent` (ADR-0071): a position gets quantity 1;
    /// one after a selected position copies its part (PART-023 "New row copies number and
    /// part of the selected row").
    pub fn new_structure_row(
        &mut self,
        rows: Rows,
        parent: ObjectId,
        after: Option<ObjectId>,
    ) -> Result<ObjectId, String> {
        let db = self.parts.as_ref().ok_or("no parts database is open")?;
        let doc = &db.session.doc;
        let mut values: Vec<(&str, Value)> = Vec::new();
        if rows == ps::POSITIONS {
            values.push((ps::POS_QUANTITY_KEY, Value::Int(1)));
            if let Some(prev) = after.and_then(|a| doc.get(a)) {
                for k in [ps::POS_PART_KEY, ps::POS_VARIANT_KEY] {
                    if let Some(v) = prev.get(k) {
                        values.push((k, v.clone()));
                    }
                }
            }
        }
        let (id, c) = rows.add(doc, parent, &values);
        self.parts_step("New row", vec![c])?;
        Ok(id)
    }
}

impl AppState {
    /// Summarize function templates (PART-021) of the assemblies and modules among `ids`,
    /// one step: how many were summarized.
    pub fn summarize_templates(&mut self, ids: &[ObjectId]) -> Result<usize, String> {
        let db = self.parts.as_ref().ok_or("no parts database is open")?;
        let doc = &db.session.doc;
        let mut changes = Vec::new();
        let mut n = 0;
        for id in ids {
            if doc.get(*id).is_some_and(ps::has_positions) {
                changes.extend(ps::summarize(doc, *id)?);
                n += 1;
            }
        }
        self.parts_step("Summarize function templates", changes)?;
        Ok(n)
    }

    /// With the user option on, summarizes `part` after a change to its positions
    /// (PART-021).
    fn summarize_automatically(&mut self, part: ObjectId) -> Result<(), String> {
        if !self.settings.bool(ps::SUMMARIZE_SETTING) {
            return Ok(());
        }
        self.summarize_templates(&[part]).map(|_| ())
    }
}

/// The record-specific tabs records `ids` share, for block editing (EDT-044).
pub fn common_tabs(doc: &Document, ids: &[ObjectId]) -> Vec<(Tab, &'static str)> {
    let mut v = ids.first().map(|id| tabs(doc, *id)).unwrap_or_default();
    for id in ids.iter().skip(1) {
        let other = tabs(doc, *id);
        v.retain(|(t, _)| other.iter().any(|(o, _)| o == t));
    }
    v
}

/// The table tab `tab` of several records edited as a block (EDT-044): the rows they all
/// have, a value differing between them shown as `<<...>>`; New appends a row to each,
/// copying the selected row; Delete removes the selected row from each.
pub fn block_tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &mut PartsEditor,
    records: &[ObjectId],
) {
    let Some(t) = table(ed.tab) else { return };
    let read_only = ed.read_only || state.parts.as_ref().is_none_or(|p| p.session.read_only);
    let Some(db) = &state.parts else { return };
    let doc = &db.session.doc;
    let reg = db.session.registry.clone();
    let fmt = state.display_format();
    let block: Vec<Vec<ObjectId>> = t
        .rows
        .block(doc, records)
        .into_iter()
        .map(|row| row.iter().map(|o| o.id).collect())
        .collect();
    let cells: Vec<Vec<String>> = block
        .iter()
        .map(|row| {
            t.columns
                .iter()
                .map(|k| {
                    let values: Vec<String> = row
                        .iter()
                        .map(|id| {
                            doc.get(*id)
                                .and_then(|o| o.get(k))
                                .map(|v| v.display(&fmt))
                                .unwrap_or_default()
                        })
                        .collect();
                    if values.windows(2).all(|w| w[0] == w[1]) {
                        values.into_iter().next().unwrap_or_default()
                    } else {
                        crate::property_panel::DIFFERENT.to_string()
                    }
                })
                .collect()
        })
        .collect();
    if ed.block_row.is_some_and(|r| r >= block.len()) {
        ed.block_row = None;
    }
    let mut result: Result<(), String> = Ok(());
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!read_only, egui::Button::new(i.tr("New")))
            .clicked()
            && let Some(db) = &state.parts
        {
            let doc = &db.session.doc;
            let mut changes = Vec::new();
            for (n, r) in records.iter().enumerate() {
                // The selected row of each record is the new row's default.
                let source = ed
                    .block_row
                    .and_then(|b| block.get(b))
                    .and_then(|row| doc.get(row[n]));
                let values: Vec<(&str, Value)> = source
                    .map(|o| {
                        o.props
                            .iter()
                            .filter(|(k, _, _)| *k != t.rows.position)
                            .map(|(k, _, v)| (k, v.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                changes.push(t.rows.add(doc, *r, &values).1);
            }
            result = state.parts_step("New row", changes);
        }
        if ui
            .add_enabled(
                !read_only && ed.block_row.is_some(),
                egui::Button::new(i.tr("Delete")),
            )
            .clicked()
            && let Some(b) = ed.block_row
            && let Some(db) = &state.parts
        {
            let doc = &db.session.doc;
            let changes: Vec<_> = block[b]
                .iter()
                .flat_map(|id| t.rows.remove(doc, *id))
                .collect();
            result = state.parts_step("Delete row", changes);
            ed.block_row = None;
        }
    });
    if let Err(e) = result {
        ed.message = Some(e);
    }
    egui::Grid::new(("block_rows", t.rows.class))
        .striped(true)
        .num_columns(t.columns.len())
        .show(ui, |ui| {
            for k in t.columns {
                let name = reg
                    .get(t.rows.class, k)
                    .map_or_else(|| (*k).to_string(), |d| d.name.clone());
                ui.strong(i.tr(&name));
            }
            ui.end_row();
            for (n, row) in cells.iter().enumerate() {
                for c in row {
                    let shown = if c.is_empty() { "–" } else { c.as_str() };
                    if ui
                        .selectable_label(ed.block_row == Some(n), shown)
                        .clicked()
                    {
                        ed.block_row = Some(n);
                    }
                }
                ui.end_row();
            }
        });
    // The selected row of every record, edited together.
    let Some(objs) = ed.block_row.and_then(|b| block.get(b)).cloned() else {
        return;
    };
    ui.separator();
    let grid_rows = crate::property_panel::rows_for(
        state,
        GridDoc::Parts,
        t.rows.class,
        &objs,
        crate::property_panel::Mode::All,
    );
    let edit = crate::property_panel::property_grid(
        state,
        GridDoc::Parts,
        ui,
        ("block_grid", t.rows.class),
        t.rows.class,
        &objs,
        &grid_rows,
        "",
    );
    if let Some(e) = edit {
        crate::property_panel::apply_edit(state, GridDoc::Parts, e, &fmt);
    }
    if let Some(m) = state.prop_ui.message.take() {
        ed.message = Some(m);
    }
}

/// The table tab `tab` of `record`.
pub fn tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &mut PartsEditor,
    record: ObjectId,
) {
    let Some(t) = table(ed.tab) else { return };
    let read_only = ed.read_only || state.parts.as_ref().is_none_or(|p| p.session.read_only);
    let Some(db) = &state.parts else { return };
    let doc = &db.session.doc;
    let reg = db.session.registry.clone();
    let fmt = state.display_format();
    // PART-022: the accessory flag; an accessory's own table is greyed.
    let mut accessory = doc.get(record).is_some_and(ps::is_accessory);
    let rows: Vec<(ObjectId, Vec<String>)> = t
        .rows
        .of(doc, record)
        .iter()
        .map(|o| {
            let cells = t
                .columns
                .iter()
                .map(|k| match (o.get(k), reg.get(t.rows.class, k)) {
                    (Some(v), Some(d)) => match &d.editor {
                        seized_core::props::Editor::Choice(c) => c
                            .iter()
                            .find(|(x, _)| x == v)
                            .map_or_else(|| v.display(&fmt), |(_, n)| i.tr(n).to_string()),
                        _ => v.display(&fmt),
                    },
                    (Some(v), None) => v.display(&fmt),
                    _ => String::new(),
                })
                .collect();
            (o.id, cells)
        })
        .collect();
    let notices = doc
        .get(record)
        .map(|o| ps::notices(doc, o))
        .unwrap_or_default();
    if ed
        .template
        .is_some_and(|s| !rows.iter().any(|(id, _)| *id == s))
    {
        ed.template = None;
    }
    let mut result: Result<(), String> = Ok(());
    // Whether the rows changed this frame (PART-021: automatic summary).
    let mut changed = false;
    if ed.tab == Tab::Accessories {
        let before = accessory;
        ui.add_enabled(
            !read_only,
            egui::Checkbox::new(&mut accessory, i.tr("Part is accessory")),
        );
        if accessory != before {
            result = state.set_part_property(
                &[record],
                ps::IS_ACCESSORY_KEY,
                0,
                Some(Value::Bool(accessory)),
            );
        }
    }
    let editable = !read_only && !(ed.tab == Tab::Accessories && accessory);
    let selected = ed.template;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(editable, egui::Button::new(i.tr("New")))
            .clicked()
        {
            match state.new_structure_row(t.rows, record, selected) {
                Ok(id) => {
                    ed.template = Some(id);
                    changed = true;
                }
                Err(e) => result = Err(e),
            }
        }
        let some = editable && selected.is_some();
        if ui
            .add_enabled(some, egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(s) = selected
            && let Some(db) = &state.parts
        {
            let c = t.rows.remove(&db.session.doc, s);
            result = state.parts_step("Delete row", c);
            changed = result.is_ok();
        }
        for (label, up) in [("Up", true), ("Down", false)] {
            if ui
                .add_enabled(some, egui::Button::new(i.tr(label)))
                .clicked()
                && let Some(s) = selected
                && let Some(db) = &state.parts
            {
                let c = t.rows.shift(&db.session.doc, s, up);
                result = state.parts_step("Move row", c);
                changed = result.is_ok();
            }
        }
        // Go to: the part, list or placement the selected row names.
        if let Some(s) = selected
            && let Some(db) = &state.parts
            && let Some(row) = db.session.doc.get(s)
        {
            let doc = &db.session.doc;
            for g in t.go {
                let (label, target) = match *g {
                    Go::PartOrList(k, v) => (
                        row.text(k).to_string(),
                        parts::find(doc, row.text(k), row.text(v))
                            .or_else(|| ps::list(doc, row.text(k)))
                            .map(|o| o.id),
                    ),
                    Go::Placement(k) => (
                        row.text(k).to_string(),
                        ps::placement(doc, row.text(k)).map(|o| o.id),
                    ),
                    Go::Pattern(k) => (
                        row.text(k).to_string(),
                        dr::pattern(doc, row.text(k)).map(|o| o.id),
                    ),
                };
                if let Some(target) = target
                    && ui.button(format!("{} {label}", i.tr("Go to"))).clicked()
                {
                    ed.sel = Some(Sel::Record(target));
                    ed.marked.clear();
                    ed.tab = Tab::Properties;
                    ed.template = None;
                }
            }
        }
    });
    // PART-021: Summarize on request; automatically after a change, below.
    if t.rows == ps::POSITIONS
        && ui
            .add_enabled(
                !read_only,
                egui::Button::new(i.tr("Summarize function templates")),
            )
            .clicked()
    {
        result = result.and(state.summarize_templates(&[record]).map(|_| ()));
    }
    if let Err(e) = result {
        ed.message = Some(e);
    }
    for n in &notices {
        ui.weak(n);
    }
    egui::Grid::new(("structure_rows", t.rows.class))
        .striped(true)
        .num_columns(t.columns.len())
        .show(ui, |ui| {
            for k in t.columns {
                let name = reg
                    .get(t.rows.class, k)
                    .map_or_else(|| (*k).to_string(), |d| d.name.clone());
                ui.strong(i.tr(&name));
            }
            ui.end_row();
            for (id, cells) in &rows {
                for (n, c) in cells.iter().enumerate() {
                    let shown = if n == 0 && c.is_empty() {
                        "–"
                    } else {
                        c.as_str()
                    };
                    if ui
                        .selectable_label(ed.template == Some(*id), shown)
                        .clicked()
                    {
                        ed.template = Some(*id);
                    }
                }
                ui.end_row();
            }
        });
    if changed && t.rows == ps::POSITIONS {
        ed.message = state.summarize_automatically(record).err();
    }
    if t.rows == dr::ITEMS
        && let Some(db) = &state.parts
        && let Some(o) = db.session.doc.get(record)
    {
        // MFG-038: the pattern as it looks from above.
        let cutouts = dr::holes(&db.session.doc, o, (0.0, 0.0), None);
        crate::drilling3d_ui::pattern_picture(state, ui, &cutouts, 140.0);
    }
    // The selected row's values.
    let Some(s) = ed.template else {
        return;
    };
    ui.separator();
    if editable && let Err(e) = manufacturing_choice(state, ui, i, t.rows, s) {
        ed.message = Some(e);
    }
    let objs = [s];
    let grid_rows = crate::property_panel::rows_for(
        state,
        GridDoc::Parts,
        t.rows.class,
        &objs,
        crate::property_panel::Mode::All,
    );
    let edit = crate::property_panel::property_grid(
        state,
        GridDoc::Parts,
        ui,
        ("structure_grid", t.rows.class),
        t.rows.class,
        &objs,
        &grid_rows,
        "",
    );
    if let Some(e) = edit {
        crate::property_panel::apply_edit(state, GridDoc::Parts, e, &fmt);
        if t.rows == ps::POSITIONS && state.prop_ui.message.is_none() {
            ed.message = state.summarize_automatically(record).err();
        }
    }
    if let Some(m) = state.prop_ui.message.take() {
        ed.message = Some(m);
    }
}

/// Above the values of row `row` of a Manufacturing or Cut-outs table (PART-027): the
/// drilling patterns of the database, or the NC outlines of the macros folder, to choose
/// from, and Clear contents.
fn manufacturing_choice(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    rows: Rows,
    row: ObjectId,
) -> Result<(), String> {
    let Some(db) = &state.parts else {
        return Ok(());
    };
    let doc = &db.session.doc;
    let Some(o) = doc.get(row) else { return Ok(()) };
    let (key, label) = if rows == dr::REFS {
        (dr::REF_NAME_KEY, "Drilling pattern")
    } else if rows == dr::ITEMS && dr::is_user_outline(o) {
        (dr::OUTLINE_KEY, "Outline file")
    } else {
        return Ok(());
    };
    let now = o.text(key).to_string();
    let mut names: Vec<String> = if key == dr::REF_NAME_KEY {
        doc.of_class(dr::PATTERN_CLASS)
            .map(|p| p.text(dr::NAME_KEY).to_string())
            .collect()
    } else {
        state.nc_outline_names()
    };
    names.sort_unstable();
    let mut set = None;
    let mut clear = false;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr(label));
        egui::ComboBox::from_id_salt(("manufacturing_choice", key))
            .selected_text(&now)
            .show_ui(ui, |ui| {
                for n in names {
                    if ui.selectable_label(n == now, &n).clicked() {
                        set = Some(n);
                    }
                }
            })
            .response
            .labelled_by(l.id);
        clear = rows == dr::REFS && ui.button(i.tr("Clear contents")).clicked();
    });
    if let Some(n) = set {
        state.set_part_property(&[row], key, 0, Some(Value::Text(n)))?;
    }
    if clear {
        let changes = [dr::REF_NAME_KEY, dr::REF_X_KEY, dr::REF_Y_KEY].map(|k| {
            seized_core::command::Change::SetProp {
                id: row,
                key: k.into(),
                slot: 0,
                value: None,
            }
        });
        state.parts_step("Clear contents", changes.into())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::format::Choice;

    #[test]
    fn rows_are_added_after_the_selected_and_tabs_follow_the_record() {
        // PART-023: a new position copies the selected row's part, quantity 1; PART-004: an
        // assembly shows Accessories and Assembly, a list Parts.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_ref().unwrap();
        let root = db.root;
        let (asm, c) = parts::new_part(&db.session.doc, root, "ASM", "").unwrap();
        s.parts_step("p", vec![c]).unwrap();
        s.set_part_property(
            &[asm],
            parts::RECORD_TYPE_KEY,
            0,
            Some(Value::Int(parts::RecordType::Assembly.code())),
        )
        .unwrap();
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert_eq!(
            tabs(doc, asm).iter().map(|(_, n)| *n).collect::<Vec<_>>(),
            [
                "Accessories",
                "Assembly",
                "Safety-related values",
                "Manufacturing"
            ]
        );
        let first = s.new_structure_row(ps::POSITIONS, asm, None).unwrap();
        s.parts_step(
            "part",
            vec![Change::set(
                first,
                ps::POS_PART_KEY,
                Value::Text("SUB".into()),
            )],
        )
        .unwrap();
        let second = s
            .new_structure_row(ps::POSITIONS, asm, Some(first))
            .unwrap();
        let doc = &s.parts.as_ref().unwrap().session.doc;
        let row = doc.get(second).unwrap();
        assert_eq!(row.text(ps::POS_PART_KEY), "SUB");
        assert_eq!(row.get(ps::POS_QUANTITY_KEY), Some(&Value::Int(1)));
        // PART-021: summarized on request, and automatically when the option is on.
        assert_eq!(s.summarize_templates(&[asm]).unwrap(), 1);
        s.set_setting(ps::SUMMARIZE_SETTING, Value::Bool(true))
            .unwrap();
        s.summarize_automatically(asm).unwrap();
        let doc = &s.parts.as_ref().unwrap().session.doc;
        let (l, c) = ps::new_list(doc, root);
        s.parts_step("list", vec![c]).unwrap();
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert_eq!(tabs(doc, l), [(Tab::Entries, "Parts")]);
    }

    #[test]
    fn an_enclosure_part_shows_doors_and_mounting_panels() {
        // PART-031 AC: an enclosure part shows Doors and Mounting panels; a plain component
        // does not; a busbar adapter shows Mounting rails.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let root = s.parts.as_ref().unwrap().root;
        let mut ids = Vec::new();
        for (number, group, sub) in [
            ("ENC", "enclosure", "general"),
            ("REL", "relays_contactors", "general"),
            ("ADP", "busbars", "adapter"),
        ] {
            let doc = &s.parts.as_ref().unwrap().session.doc;
            let (p, c) = parts::new_part(doc, root, number, "").unwrap();
            s.parts_step("p", vec![c]).unwrap();
            for (k, v) in [(parts::GROUP_KEY, group), (parts::SUBGROUP_KEY, sub)] {
                s.set_part_property(&[p], k, 0, Some(Value::Text(v.into())))
                    .unwrap();
            }
            ids.push(p);
        }
        let doc = &s.parts.as_ref().unwrap().session.doc;
        let names = |id| {
            tabs(doc, id)
                .into_iter()
                .map(|(_, n)| n)
                .collect::<Vec<_>>()
        };
        let enc = names(ids[0]);
        assert!(
            enc.contains(&"Doors") && enc.contains(&"Mounting panels"),
            "{enc:?}"
        );
        assert!(enc.contains(&"Locked areas"));
        let rel = names(ids[1]);
        assert!(
            !rel.contains(&"Doors") && !rel.contains(&"Mounting panels"),
            "{rel:?}"
        );
        assert!(names(ids[2]).contains(&"Mounting rails"));
        // A row in the Mounting panels table.
        let row = s.new_structure_row(ps::PANELS, ids[0], None).unwrap();
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert_eq!(ps::PANELS.of(doc, ids[0])[0].id, row);
    }
}
