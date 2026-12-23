//! The connection points of a 3D placement in its properties (T14.9, ADR-0239; spec P3D-035,
//! PART-028): the table with its columns by scheme and each row's status against the part,
//! the local pattern, Adapt connection point pattern, and the pattern generated into the
//! parts database.

use eframe::egui;
use seized_core::command::Change;
use seized_core::object::{Object, ObjectId};
use seized_core::part_data as pd;
use seized_core::placement3d as p3;
use seized_core::point_pattern3d::{self as pp, Row, Status};
use seized_core::props::{Editor, PropertyDef, PropertyRegistry};
use seized_core::routing3d::{self as r3, RoutingDirection};
use seized_core::value::{Value, ValueType};

use crate::column_schemes::ColumnTable;
use crate::i18n::I18n;
use crate::state::AppState;

/// The connection point table's columns and their schemes (P3D-035). The designation is
/// always shown, first.
pub const COLUMN_TABLE: ColumnTable = ColumnTable {
    group: "connection_point_columns",
    columns_setting: "user.connection_points.columns",
    scheme_setting: "user.connection_points.column_scheme",
    default: seized_core::settings::CONNECTION_POINT_COLUMNS,
    schemes: |s| &mut s.point_column_schemes,
};

/// The connection point pattern tab of a 3D placement, as edited.
#[derive(Debug, Clone, PartialEq)]
pub struct PointsTab {
    local: bool,
    rows: Vec<Row>,
    /// What the placement had when the dialog opened: only a change is stored.
    stored: (bool, Vec<Row>),
    scheme_name: String,
    error: Option<String>,
}

impl PointsTab {
    fn changed(&self) -> bool {
        (self.local, &self.rows) != (self.stored.0, &self.stored.1)
    }
}

impl AppState {
    /// The tab for object `o`; none when it is no 3D placement.
    pub(crate) fn points_tab(&self, o: &Object) -> Option<PointsTab> {
        if !p3::is_item(o) {
            return None;
        }
        let local = r3::is_local(o);
        let rows = pp::rows(&self.session()?.doc, o, &self.completion());
        Some(PointsTab {
            local,
            stored: (local, rows.clone()),
            rows,
            scheme_name: String::new(),
            error: None,
        })
    }

    /// The changes storing tab `t` at placement `o`.
    pub(crate) fn point_table_changes(
        &self,
        o: &Object,
        t: &PointsTab,
    ) -> Result<Vec<Change>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        if !t.changed() {
            return Ok(Vec::new());
        }
        let nameless = |r: &Row| r.point.text(pd::POINT_DESIGNATION_KEY).trim().is_empty();
        if t.rows.iter().any(nameless) {
            return Err("A connection point needs a designation".into());
        }
        Ok(pp::store(doc, o, t.local, &t.rows, &self.completion()))
    }

    /// Generate connection point pattern (P3D-035, PART-028): a new pattern of the parts
    /// database with the points of placement `item`, opened there to be named and assigned.
    pub fn generate_point_pattern(&mut self, item: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(item).ok_or("Select a 3D placement")?;
        let points: Vec<Object> = pp::rows(doc, o, &self.completion())
            .into_iter()
            .filter(|r| r.status != Status::PartOnly)
            .map(|r| r.point)
            .collect();
        if points.is_empty() {
            return Err("The item has no connection points".into());
        }
        self.in_parts_management(|s| s.store_point_pattern(&points))
    }

    fn store_point_pattern(&mut self, points: &[Object]) -> Result<(), String> {
        self.open_parts_editor()?;
        let Some(editor) = self.parts_editor.as_ref() else {
            return Err("Answer the question about the parts database first".into());
        };
        if editor.read_only {
            return Err("The parts database is open for viewing only".into());
        }
        let label = self
            .i18n
            .tr("Generate connection point pattern")
            .to_string();
        let db = self.parts_database()?;
        let (id, changes) = pp::generate_pattern(&db.session.doc, db.root, points);
        db.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        if let Some(editor) = self.parts_editor.as_mut() {
            editor.sel = Some(crate::parts_editor::Sel::Record(id));
            editor.marked.clear();
            editor.tab = crate::parts_editor::Tab::Points;
        }
        Ok(())
    }

    /// The rows of the table after an edit: a local pattern compared with the part's again.
    fn compare_points(&self, item: ObjectId, t: &mut PointsTab) {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return;
        };
        let Some(o) = doc.get(item).filter(|_| t.local) else {
            return;
        };
        let points = std::mem::take(&mut t.rows)
            .into_iter()
            .filter(|r| r.status != Status::PartOnly)
            .map(|r| r.point)
            .collect();
        t.rows = pp::compared(doc, o, points, &self.completion());
    }
}

/// The properties a column can show, by key and name.
fn columns() -> Vec<PropertyDef> {
    PropertyRegistry::shared()
        .class(pd::POINT_CLASS)
        .filter(|d| d.key != pd::POINT_POSITION_KEY && !d.internal && !d.read_only)
        .cloned()
        .collect()
}

/// The table and the commands above it.
pub fn tab_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    item: ObjectId,
    t: &mut PointsTab,
) {
    let mut compare = false;
    ui.horizontal(|ui| {
        if ui
            .checkbox(&mut t.local, i.tr("Local connection point pattern"))
            .on_hover_text(i.tr(
                "The item keeps connection points of its own, whatever becomes of its part",
            ))
            .changed()
        {
            if t.local {
                compare = true;
            } else if let Some(s) = state.session() {
                t.rows = pp::part_rows(&s.doc, item, &state.completion());
            }
        }
        if ui
            .button(i.tr("Adapt connection point pattern"))
            .on_hover_text(i.tr(
                "A local pattern without the points that contradict the device in the schematic, and with those only the device has",
            ))
            .clicked()
            && let Some(s) = state.session()
            && let Some(o) = s.doc.get(item)
        {
            t.rows = pp::adapted(&s.doc, o, &state.completion());
            t.local = true;
        }
        columns_menu(state, ui, i, t);
    });
    let defs = columns();
    let shown: Vec<&PropertyDef> = COLUMN_TABLE
        .columns(state)
        .iter()
        .filter_map(|k| defs.iter().find(|d| d.key == *k))
        .collect();
    // An action on row k.
    enum Ask {
        Remove(usize),
        TakeOver(usize),
    }
    let mut ask = None;
    egui::ScrollArea::both().max_height(320.0).show(ui, |ui| {
        egui::Grid::new("connection_points_3d")
            .striped(true)
            .show(ui, |ui| {
                ui.strong(i.tr("Row"));
                ui.strong(i.tr("Status"));
                for d in &shown {
                    ui.strong(i.tr(&d.name)).on_hover_text(i.tr(&d.description));
                }
                ui.strong("");
                ui.end_row();
                for (k, row) in t.rows.iter_mut().enumerate() {
                    ui.label((k + 1).to_string());
                    ui.label(i.tr(row.status.label()));
                    for d in &shown {
                        // Without a local pattern only what identifies the point.
                        let identifying = pp::IDENTITY_KEYS.contains(&d.key.as_str());
                        let edit = row.status != Status::PartOnly && (t.local || identifying);
                        ui.add_enabled_ui(edit, |ui| {
                            compare |= cell(ui, i, k, d, &mut row.point);
                        });
                    }
                    let (label, what) = if row.status == Status::PartOnly {
                        ("Take over", Ask::TakeOver(k))
                    } else {
                        ("Remove", Ask::Remove(k))
                    };
                    if ui
                        .add_enabled(t.local, egui::Button::new(i.tr(label)))
                        .clicked()
                    {
                        ask = Some(what);
                    }
                    ui.end_row();
                }
            });
    });
    match ask {
        Some(Ask::Remove(k)) => {
            t.rows.remove(k);
            compare = true;
        }
        Some(Ask::TakeOver(k)) => {
            t.rows[k].status = Status::Unchanged;
            compare = true;
        }
        None => {}
    }
    if t.local && ui.button(i.tr("Add point")).clicked() {
        let taken = |d: &str| {
            let mut points = t
                .rows
                .iter()
                .map(|r| r.point.text(pd::POINT_DESIGNATION_KEY));
            points.any(|x| x == d)
        };
        let next = (1..)
            .map(|n: u32| n.to_string())
            .find(|d| !taken(d))
            .unwrap_or_default();
        let mut point = pp::new_point(item, &next);
        for (key, v) in r3::VECTOR_KEYS.iter().zip([0.0, 0.0, 1.0]) {
            point.props.insert_raw(key, 0, Value::Coord(v));
        }
        t.rows.push(Row {
            point,
            status: Status::PlacementOnly,
        });
        compare = true;
    }
    if compare {
        state.compare_points(item, t);
    }
    crate::backstage::show_error(ui, &t.error);
}

/// Columns…: which properties the table shows, in which order, and named schemes of them.
fn columns_menu(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, t: &mut PointsTab) {
    let mut cmd = None;
    let mut keys = COLUMN_TABLE.columns(state);
    let mut changed = false;
    crate::widgets::form_menu_button(ui, i.tr("Columns…"), |ui| {
        cmd = crate::widgets::scheme_bar(
            ui,
            i,
            "connection_point_columns",
            &state.point_column_schemes,
            &COLUMN_TABLE.chosen(state, &state.point_column_schemes),
        );
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut t.scheme_name)
                .labelled_by(l.id);
        });
        ui.separator();
        let candidates: Vec<(String, String)> =
            columns().into_iter().map(|d| (d.key, d.name)).collect();
        changed = crate::widgets::KeyList {
            id_salt: "connection_point_columns_list",
            candidates: &candidates,
            fixed: &[pd::POINT_DESIGNATION_KEY],
            editable: true,
        }
        .show(ui, i, &mut keys);
    });
    if changed {
        t.error = COLUMN_TABLE.show(state, &keys).err();
    }
    if let Some(cmd) = cmd {
        t.error = COLUMN_TABLE.run(state, cmd, &mut t.scheme_name, i).err();
    }
}

/// The cell of property `d` of point `o` in row `k`; whether it was changed.
fn cell(ui: &mut egui::Ui, i: &I18n, k: usize, d: &PropertyDef, o: &mut Object) -> bool {
    let before = o.get(&d.key).cloned();
    let choices = match &d.editor {
        Editor::Choice(list) => Some(
            list.iter()
                .map(|(v, name)| (v.clone(), name.to_string()))
                .collect::<Vec<_>>(),
        ),
        _ if d.key == r3::ROUTING_DIRECTION_KEY => Some(
            RoutingDirection::ALL
                .iter()
                .map(|d| (Value::Int(d.code()), d.label().to_string()))
                .collect(),
        ),
        _ => None,
    };
    let mut after = before.clone();
    match (choices, d.value_type) {
        (Some(list), _) => {
            let current = before.as_ref().or(list.first().map(|(v, _)| v)).cloned();
            let name = list
                .iter()
                .find(|(v, _)| Some(v) == current.as_ref())
                .map_or("", |(_, n)| n.as_str());
            crate::widgets::choice(ui, ("point_cell", k, &d.key), i.tr(name), |ui| {
                for (v, name) in &list {
                    let on = Some(v) == current.as_ref();
                    if ui.selectable_label(on, i.tr(name)).clicked() {
                        after = Some(v.clone());
                    }
                }
            });
        }
        (None, ValueType::Bool) => {
            let mut on = matches!(before, Some(Value::Bool(true)));
            if ui.checkbox(&mut on, "").changed() {
                after = Some(Value::Bool(on));
            }
        }
        (None, ValueType::Dec | ValueType::Coord | ValueType::Int) => {
            let given = match before {
                Some(Value::Dec(v) | Value::Coord(v)) => Some(v),
                Some(Value::Int(n)) => Some(n as f64),
                _ => None,
            };
            let mut v = given.unwrap_or(0.0);
            // No value is an empty field, and emptying it takes the value away: a point
            // without a position lies where its designation puts it.
            let r = ui.add(
                egui::DragValue::new(&mut v)
                    .speed(0.1)
                    .custom_formatter(move |v, decimals| {
                        if v.is_nan() || (given.is_none() && v == 0.0) {
                            String::new()
                        } else {
                            egui::emath::format_with_decimals_in_range(v, decimals)
                        }
                    })
                    .custom_parser(|t| match t.trim() {
                        "" => Some(f64::NAN),
                        t => t.replace(',', ".").parse().ok(),
                    }),
            );
            if r.changed() {
                after = (!v.is_nan()).then(|| match d.value_type {
                    ValueType::Int => Value::Int(v.round() as i64),
                    ValueType::Dec => Value::Dec(v),
                    _ => Value::Coord(v),
                });
            }
        }
        _ => {
            let mut text = before
                .as_ref()
                .and_then(Value::as_text)
                .unwrap_or("")
                .to_string();
            let field = egui::TextEdit::singleline(&mut text).desired_width(70.0);
            if ui.add(field).changed() {
                after = (!text.is_empty()).then_some(Value::Text(text));
            }
        }
    }
    if after == before {
        return false;
    }
    match after {
        Some(v) => o.props.insert_raw(&d.key, 0, v),
        None => o.props.remove(&d.key, 0),
    };
    true
}
