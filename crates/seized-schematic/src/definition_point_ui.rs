//! Connection definition points in the editor (T4.4, ADR-0043; spec CON-025…027, CON-030…032,
//! CON-040, CON-041, CON-044): placing them on lines (a click, or a drag across several),
//! their properties dialog with the Connection definition point, Display, Connection
//! graphic and Symbol data tabs, the next free designation (Ctrl+N), and exchanging source
//! and target of the connections under the selected definition points.

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use crate::tools::Tool;
use eframe::egui;
use seized_core::command::Change;
use seized_core::connection::{self, ConnectionRepresentation};
use seized_core::connection_data::{self as cd, CrossSectionUnit, LengthUnit, ValidData};
use seized_core::definition_point as dp;
use seized_core::format::Choice;
use seized_core::identifier::{Block, DEVICE_BLOCKS};
use seized_core::object::{Object, ObjectId};
use seized_core::symbol::VariantName;
use seized_core::value::{MlText, Value};
use seized_geom::{Point, Shape};

/// The tabs (CON-027: Connection definition point, Display, Connection graphic; the symbol's
/// variant on Symbol data).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Data,
    Display,
    Graphic,
    SymbolData,
    /// FLU-012: on a single-line connection, the multi-line connections it stands for.
    Interconnect,
}

/// The dialog's state: the definition point's values as edited.
#[derive(Debug, Clone, PartialEq)]
pub struct DefinitionPointDialog {
    pub id: ObjectId,
    pub tab: Tab,
    /// Properties (global) of a connection (EDT-059): its representations take the edits
    /// where they have values.
    pub global: bool,
    pub designation: String,
    pub description: String,
    /// The cable or conduit the connection belongs to, as a DT (CON-029).
    pub cable: String,
    pub color: String,
    pub pair_index: String,
    pub cross_section: String,
    pub cross_unit: CrossSectionUnit,
    /// Typed with or without its unit ("5 ft"); a typed unit replaces `length_unit`.
    pub length: String,
    pub length_unit: LengthUnit,
    pub type_designation: String,
    pub valid: ValidData,
    pub definition: String,
    pub representation: ConnectionRepresentation,
    pub exchange: bool,
    /// Connection graphic (CON-041).
    pub line: LineFormat,
    pub variant: VariantName,
    pub display: Option<crate::arrangement_ui::Display>,
    pub error: Option<String>,
    /// Editing a connection instead of a definition point (CON-040): `id` is the
    /// connection's.
    pub connection: Option<ConnectionSubject>,
    /// The connections the point can take its data from, listed (CON-034).
    pub existing: Option<Vec<ObjectId>>,
    /// The Interconnect devices tab (FLU-013), of a point on a single-line connection.
    pub interconnect: Option<crate::interconnect_ui::Interconnect>,
}

/// A connection in the dialog (CON-040): its ends, which an unplaced one takes as entered
/// (CON-033: repairing an empty end; CON-024: the direction of a partial connection).
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectionSubject {
    pub unplaced: bool,
    pub source: Option<seized_core::connection::End>,
    pub target: Option<seized_core::connection::End>,
}

/// The connection definitions offered (CON-027: only connection definitions), the
/// project's own after the delivered ones.
pub fn connection_definitions(state: &AppState) -> Vec<(&'static str, &'static str)> {
    let prefix = connection::definition_for(seized_core::point_logic::PointKind::Undefined);
    let group = prefix.rsplit_once('/').map_or("", |(g, _)| g);
    let own = state
        .session()
        .map(|s| seized_core::own_definitions::in_document(&s.doc))
        .unwrap_or_default();
    seized_core::function_definitions::library()
        .definitions
        .iter()
        .chain(own)
        .filter(|d| !d.deprecated && d.key.starts_with(group))
        .map(|d| (d.key.as_str(), d.name()))
        .collect()
}

fn text_of(o: &Object, key: &str) -> String {
    o.text(key).to_string()
}

fn ml_of(o: &Object, key: &str, lang: &seized_core::value::Lang) -> String {
    match o.get(key) {
        Some(Value::MlText(m)) => m.get(lang, lang).unwrap_or("").to_string(),
        Some(Value::Text(t)) => t.clone(),
        _ => String::new(),
    }
}

fn int_of(o: &Object, key: &str) -> Option<i64> {
    o.get(key).and_then(Value::as_int)
}

fn number_text(v: Option<f64>) -> String {
    v.map(|v| format!("{v}")).unwrap_or_default()
}

/// Parses a number typed with a decimal point or comma; empty is none.
fn parse_number(text: &str) -> Result<Option<f64>, String> {
    let t = text.trim().replace(',', ".");
    if t.is_empty() {
        return Ok(None);
    }
    t.parse()
        .map(Some)
        .map_err(|_| format!("'{text}' is not a number"))
}

impl AppState {
    /// Opens the properties of definition point `id` (CON-027).
    pub fn open_definition_point(&mut self, id: ObjectId) {
        let Some(s) = self.session() else { return };
        let Some(o) = s.doc.get(id).filter(|o| o.class == dp::CLASS) else {
            return;
        };
        let d = self.data_dialog(o);
        self.dialog = Some(Dialog::DefinitionPoint(Box::new(d)));
    }

    /// Opens the properties of connection `id` (CON-040): the Connection and Connection
    /// graphic tabs, with its ends.
    pub fn open_connection(&mut self, id: ObjectId) {
        let Some(s) = self.session() else { return };
        let Some(o) = s.doc.get(id) else { return };
        let Some(c) = seized_core::connection::ConnectionRef::of(o) else {
            return;
        };
        let mut d = self.data_dialog(o);
        d.connection = Some(ConnectionSubject {
            unplaced: seized_core::unplaced::is_unplaced(o),
            source: c.source(),
            target: c.target(),
        });
        self.dialog = Some(Dialog::DefinitionPoint(Box::new(d)));
    }

    /// Properties (global) of connection `id` (EDT-059, CON-039).
    pub fn open_connection_global(&mut self, id: ObjectId) {
        self.open_connection(id);
        if let Some(Dialog::DefinitionPoint(d)) = &mut self.dialog {
            d.global = true;
        }
    }

    /// The dialog's fields from a definition point's or a connection's data.
    fn data_dialog(&self, o: &Object) -> DefinitionPointDialog {
        let id = o.id;
        let syntax = &self.page_structure.syntax;
        let cable = syntax.format_blocks(
            DEVICE_BLOCKS
                .iter()
                .chain([&Block::Device])
                .map(|b| (*b, o.text(b.key()))),
        );
        DefinitionPointDialog {
            id,
            tab: Tab::Data,
            global: false,
            designation: text_of(o, cd::DESIGNATION_KEY),
            description: ml_of(o, cd::DESCRIPTION_KEY, &self.lang),
            cable,
            color: text_of(o, cd::COLOR_KEY),
            pair_index: text_of(o, cd::PAIR_INDEX_KEY),
            cross_section: text_of(o, cd::CROSS_SECTION_KEY),
            cross_unit: int_of(o, cd::CROSS_SECTION_UNIT_KEY)
                .map_or(CrossSectionUnit::AsInProject, CrossSectionUnit::from_code),
            length: number_text(o.get(cd::LENGTH_KEY).and_then(Value::as_dec)),
            length_unit: int_of(o, cd::LENGTH_UNIT_KEY)
                .map_or(LengthUnit::AsInProject, LengthUnit::from_code),
            type_designation: text_of(o, cd::TYPE_DESIGNATION_KEY),
            valid: cd::valid_data(o),
            definition: text_of(o, connection::DEFINITION_KEY),
            representation: int_of(o, connection::REPRESENTATION_KEY).map_or(
                ConnectionRepresentation::NotDefined,
                ConnectionRepresentation::from_code,
            ),
            exchange: o
                .get(connection::EXCHANGE_KEY)
                .and_then(Value::as_bool)
                .unwrap_or(false),
            line: LineFormat::of(o),
            variant: seized_core::component::SymbolRef::of(o).map_or(VariantName::A, |r| r.variant),
            display: self.component_display(o),
            error: None,
            connection: None,
            existing: None,
            interconnect: self.interconnect_at(id),
        }
    }

    /// The values OK sets (CON-027, CON-040): each property set or cleared as edited. A
    /// point taking only the designation keeps the rest as it is.
    fn edited_values(
        &self,
        d: &DefinitionPointDialog,
        o: &Object,
    ) -> Result<Vec<(&'static str, Option<Value>)>, String> {
        let text = |t: &str| (!t.trim().is_empty()).then(|| Value::Text(t.trim().to_string()));
        let mut set: Vec<(&'static str, Option<Value>)> =
            vec![(cd::DESIGNATION_KEY, text(&d.designation))];
        if d.connection.is_none() {
            set.push((cd::VALID_DATA_KEY, Some(Value::Int(d.valid.code()))));
        }
        if d.valid != ValidData::OnlyDesignation {
            let mut description = match o.get(cd::DESCRIPTION_KEY) {
                Some(Value::MlText(m)) => m.clone(),
                _ => MlText::new(),
            };
            description.set(self.lang.clone(), d.description.trim());
            let (length, typed_unit) = match cd::parse_length(&d.length) {
                Some((v, u)) => (Some(v), u),
                None if d.length.trim().is_empty() => (None, None),
                None => return Err(format!("'{}' is not a length", d.length)),
            };
            let length_unit = typed_unit.unwrap_or(d.length_unit);
            set.extend([
                (
                    cd::DESCRIPTION_KEY,
                    (!description.is_empty()).then_some(Value::MlText(description)),
                ),
                (cd::COLOR_KEY, text(&d.color)),
                (cd::PAIR_INDEX_KEY, text(&d.pair_index)),
                (cd::CROSS_SECTION_KEY, text(&d.cross_section)),
                (
                    cd::CROSS_SECTION_UNIT_KEY,
                    text(&d.cross_section).map(|_| Value::Int(d.cross_unit.code())),
                ),
                (cd::LENGTH_KEY, length.map(Value::Dec)),
                (
                    cd::LENGTH_UNIT_KEY,
                    length.map(|_| Value::Int(length_unit.code())),
                ),
                (cd::TYPE_DESIGNATION_KEY, text(&d.type_designation)),
                (connection::DEFINITION_KEY, text(&d.definition)),
                (
                    connection::REPRESENTATION_KEY,
                    (d.representation != ConnectionRepresentation::NotDefined)
                        .then(|| Value::Int(d.representation.code())),
                ),
                (
                    connection::EXCHANGE_KEY,
                    d.exchange.then_some(Value::Bool(true)),
                ),
            ]);
            set.extend(d.line.props()?);
            // The cable or conduit DT, block by block.
            let blocks: Vec<Block> = DEVICE_BLOCKS
                .iter()
                .copied()
                .chain([Block::Device])
                .collect();
            let parsed = self
                .page_structure
                .syntax
                .parse_tag(d.cable.trim(), &blocks)
                .map_err(|e| format!("Cable / conduit: {e}"))?;
            for b in &blocks {
                let v = parsed
                    .blocks
                    .iter()
                    .find(|(x, _)| x == b)
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("");
                set.push((b.key(), text(v)));
            }
        }
        if d.connection.is_none() {
            set.push((
                seized_core::component::VARIANT_KEY,
                Some(Value::Text(d.variant.label().into())),
            ));
        }
        Ok(set)
    }

    /// The changes OK makes to the definition point (CON-027).
    fn definition_point_changes(&self, d: &DefinitionPointDialog) -> Result<Vec<Change>, String> {
        let s = self.session().ok_or("no project is open")?;
        let o = s.doc.get(d.id).ok_or("the definition point is gone")?;
        let set = self.edited_values(d, o)?;
        let mut changes: Vec<Change> = set
            .into_iter()
            .filter(|(k, v)| o.get(k) != v.as_ref())
            .map(|(k, v)| Change::SetProp {
                id: d.id,
                key: k.into(),
                slot: 0,
                value: v,
            })
            .collect();
        if let Some(disp) = &d.display {
            changes.extend(disp.changes(o));
        }
        Ok(changes)
    }

    /// OK on a connection (CON-040): an unplaced one takes its data and ends itself; a
    /// placed one's data go to its definition point, placed when it has none (CON-026,
    /// CON-044).
    fn apply_connection(
        &mut self,
        d: &DefinitionPointDialog,
        c: &ConnectionSubject,
    ) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let o = s.doc.get(d.id).ok_or("the connection is gone")?;
        let options = s.connections.clone();
        let values = self.edited_values(d, o)?;
        let mut changes = seized_core::unplaced::set_data(&s.doc, d.id, &values, &options)?;
        // EDT-059, EDT-060: the connection's representations take each edited value where
        // they have one.
        if d.global {
            let reps =
                seized_core::global::connection_representations(&s.doc, d.id, &self.completion());
            for r in reps.into_iter().filter(|r| *r != d.id) {
                let Some(ro) = s.doc.get(r) else {
                    continue;
                };
                let filled = |v: Option<&Value>| match v {
                    None => false,
                    Some(Value::Text(t)) => !t.is_empty(),
                    Some(Value::MlText(m)) => !m.is_empty(),
                    Some(_) => true,
                };
                let vals: Vec<(&'static str, Option<Value>)> = values
                    .iter()
                    .filter(|(k, v)| o.get(k) != v.as_ref() && filled(ro.get(k)))
                    .cloned()
                    .collect();
                if !vals.is_empty() {
                    changes.extend(seized_core::unplaced::set_data(&s.doc, r, &vals, &options)?);
                }
            }
        }
        if c.unplaced {
            changes.extend(seized_core::unplaced::set_ends(
                &s.doc, d.id, c.source, c.target, &options,
            )?);
        }
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Connection").to_string();
        // An unplaced connection's ends, definition and representation are the system's on
        // a placed one: read-only to users, so this step is committed as the system's.
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    fn apply_definition_point(&mut self, d: &DefinitionPointDialog) -> Result<(), String> {
        // CON-009: a designation changed by hand may go to the potential's other connections.
        let before = self.session().and_then(|s| {
            let o = s.doc.get(d.id)?;
            Some(o.text(cd::DESIGNATION_KEY).to_string())
        });
        let result = self.apply_definition_point_inner(d);
        let changed = before.is_some_and(|b| b != d.designation.trim());
        if result.is_ok() && changed {
            let connections = match &d.connection {
                Some(_) => vec![d.id],
                None => self
                    .session()
                    .and_then(|s| {
                        let o = s.doc.get(d.id)?;
                        Some(dp::connections_of(&s.doc, o, &s.connections))
                    })
                    .unwrap_or_default(),
            };
            let designation = d.designation.trim().to_string();
            // The dialog closing replaces itself with the offer after this frame.
            self.pending_carry = Some((connections, designation));
        }
        result
    }

    fn apply_definition_point_inner(&mut self, d: &DefinitionPointDialog) -> Result<(), String> {
        if let Some(c) = d.connection.clone() {
            return self.apply_connection(d, &c);
        }
        let changes = self.definition_point_changes(d)?;
        let page = self
            .session()
            .and_then(|s| s.doc.get(d.id))
            .and_then(|o| o.parent)
            .ok_or("the definition point is not placed")?;
        let label = self.i18n.tr("Connection definition point").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// A pick of the definition point command (CON-027): a point on the line nearest the
    /// click, whose properties open at once.
    pub fn place_definition_point(
        &mut self,
        page: ObjectId,
        at: Point,
        tol: f64,
        variant: Option<VariantName>,
    ) -> Result<(), String> {
        let variant = variant.or_else(|| self.manual_definition_point_variant(page));
        // CAB-012: a cable connection of a cable part being inserted carries its core's data.
        let data = self.cable_point_data();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let Some((id, changes)) = dp::place(doc, page, at, tol, variant, &data)? else {
            return Err("Click a connection line".into());
        };
        if self.inserting_cable.is_some() {
            let label = self.i18n.tr("Insert cable connection").to_string();
            self.commit_on_page(page, label, changes)?;
            return self.cable_step_done();
        }
        let label = self
            .i18n
            .tr("Insert connection definition point")
            .to_string();
        self.commit_on_page(page, label, changes)?;
        self.open_definition_point(id);
        Ok(())
    }

    /// A drag of the definition point command across lines (CON-027): one point on each,
    /// one step, without the dialog.
    pub(crate) fn place_definition_points_across(
        &mut self,
        page: ObjectId,
        from: Point,
        to: Point,
    ) -> Result<(), String> {
        let Tool::PlaceDefinitionPoint { variant } = self.tools.active else {
            return Ok(());
        };
        let variant = variant.or_else(|| self.manual_definition_point_variant(page));
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (ids, changes) = dp::place_across(doc, page, from, to, variant)?;
        if ids.is_empty() {
            return Ok(());
        }
        let label = self
            .i18n
            .tr("Insert connection definition point")
            .to_string();
        self.commit_on_page(page, label, changes)
    }

    /// The project's default variant of definition points placed by hand on `page`
    /// (CON-044); none: matching each line.
    fn manual_definition_point_variant(&self, page: ObjectId) -> Option<VariantName> {
        let o = self.session()?.doc.get(page)?;
        cd::manual_variant(&self.settings, seized_core::page::PageRef(o).page_type())
    }

    /// Whether a press-drag places definition points across lines.
    pub(crate) fn drags_definition_points(&self) -> bool {
        matches!(self.tools.active, Tool::PlaceDefinitionPoint { .. })
    }

    /// The preview of a definition point drag: the drag line and a diamond on every line
    /// it crosses.
    pub(crate) fn definition_point_drag_preview(
        &self,
        page: ObjectId,
        cursor: Point,
    ) -> Option<Vec<Shape>> {
        let from = self
            .multi_connect
            .filter(|_| self.drags_definition_points() || self.drags_piping_points())?;
        let doc = &self.session()?.doc;
        let (_, changes) = dp::place_across(doc, page, from, cursor, None).ok()?;
        let mut v = vec![Shape::Line { a: from, b: cursor }];
        for c in changes {
            if let Change::Insert(o) = c
                && let Some(at) = dp::insertion_point(&o)
            {
                v.push(Shape::Circle {
                    center: at,
                    radius: 0.8,
                });
            }
        }
        Some(v)
    }

    /// Edit > Exchange source and target (CON-025): the connections under the selected
    /// definition points, as one step.
    pub fn exchange_source_and_target(&mut self) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let options = s.connections.clone();
        let mut ids: Vec<ObjectId> = Vec::new();
        for id in &self.element_selection.ids {
            if let Some(o) = s.doc.get(*id).filter(|o| o.class == dp::CLASS) {
                for c in dp::connections_of(&s.doc, o, &options) {
                    if !ids.contains(&c) {
                        ids.push(c);
                    }
                }
            }
        }
        // Without definition points selected, the connections of the pages selected in the
        // page navigator.
        if ids.is_empty() {
            let pages = self.selection();
            ids = seized_core::connection::connections(&s.doc)
                .filter(|c| c.pages().iter().any(|p| pages.contains(p)))
                .map(|c| c.0.id)
                .collect();
        }
        if ids.is_empty() {
            return Err("Select connection definition points, or pages with connections".into());
        }
        let changes = seized_core::unplaced::exchange(&s.doc, &ids, &options)?;
        self.commit_connections("Exchange source and target", changes)
    }

    /// Use existing connection `from` at definition point `point` (CON-034), one step.
    pub fn use_existing_connection(
        &mut self,
        point: ObjectId,
        from: ObjectId,
    ) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let changes = seized_core::unplaced::use_existing(&s.doc, point, from, &s.connections)?;
        let page = s
            .doc
            .get(point)
            .and_then(|o| o.parent)
            .ok_or("the definition point is not placed")?;
        let label = self.i18n.tr("Use existing connection").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Whether definition points are among the selected elements.
    pub fn has_selected_definition_points(&self) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        self.element_selection
            .ids
            .iter()
            .any(|id| s.doc.get(*id).is_some_and(|o| o.class == dp::CLASS))
    }

    /// The next free designation for the dialog's designation field (CON-027, Ctrl+N).
    fn next_free_designation(&self, typed: &str) -> String {
        self.session()
            .map(|s| cd::next_free_designation(&s.doc, typed))
            .unwrap_or_default()
    }
}

/// A function's connection point as shown in the navigator and dialogs: its DT, then the
/// point's designation (or number); empty when the function is gone (CON-033).
pub fn end_label(state: &AppState, end: Option<seized_core::connection::End>) -> String {
    let (Some(e), Some(s)) = (end, state.session()) else {
        return String::new();
    };
    let Some(o) = s.doc.get(e.function) else {
        return String::new();
    };
    let dt = seized_core::device_tag::shown(&s.doc, o, &state.completion());
    seized_core::connection::end_name(&dt, o, e.point)
}

/// Every connection point of the project's functions with its label, for picking an end.
fn function_points(state: &AppState) -> Vec<(seized_core::connection::End, String)> {
    let Some(s) = state.session() else {
        return Vec::new();
    };
    let mut out: Vec<(seized_core::connection::End, String)> = s
        .doc
        .of_class(seized_core::function::CLASS)
        .flat_map(|o| {
            let n = seized_core::function::Function(o).point_count();
            (1..=n).map(move |point| seized_core::connection::End {
                function: o.id,
                point,
            })
        })
        .map(|e| (e, end_label(state, Some(e))))
        .collect();
    out.sort_by(|a, b| {
        seized_core::page::NaturalKey::new(&a.1).cmp(&seized_core::page::NaturalKey::new(&b.1))
    });
    out
}

/// The Source and Target rows of a grid, each a pick of a connection point.
pub fn ends_rows(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    source: &mut Option<seized_core::connection::End>,
    target: &mut Option<seized_core::connection::End>,
) {
    let points = function_points(state);
    for (label, end) in [("Source", source), ("Target", target)] {
        let l = ui.label(i.tr(label));
        end_picker(state, ui, i, label, end, &points, l.id);
        ui.end_row();
    }
}

fn end_picker(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    end: &mut Option<seized_core::connection::End>,
    points: &[(seized_core::connection::End, String)],
    label: egui::Id,
) {
    let current = end_label(state, *end);
    egui::ComboBox::from_id_salt(("connection_end", id))
        .selected_text(current)
        .show_ui(ui, |ui| {
            ui.selectable_value(end, None, i.tr("(none)"));
            for (e, text) in points {
                ui.selectable_value(end, Some(*e), text);
            }
        })
        .response
        .labelled_by(label);
}

/// A choice from `C`, labelled by `label` for accessibility.
pub(crate) fn unit_combo<C: Choice + PartialEq>(
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    value: &mut C,
    label: egui::Id,
) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(i.tr(value.name()))
        .show_ui(ui, |ui| {
            for c in C::ALL {
                ui.selectable_value(value, *c, i.tr(c.name()));
            }
        })
        .response
        .labelled_by(label);
}

fn data_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut DefinitionPointDialog) {
    let colors = cd::parse_color_table(&state.settings.text(cd::COLOR_TABLE_SETTING));
    let sections =
        cd::parse_cross_section_table(&state.settings.text(cd::CROSS_SECTION_TABLE_SETTING));
    let rest = d.valid != ValidData::OnlyDesignation;
    // A labelled single-line field, enabled while the point takes more than its designation.
    let field = |ui: &mut egui::Ui, label: &str, value: &mut String, enabled: bool| {
        let l = ui.add_enabled(enabled, egui::Label::new(i.tr(label)));
        ui.add_enabled(enabled, egui::TextEdit::singleline(value))
            .labelled_by(l.id);
        ui.end_row();
    };
    egui::Grid::new("cdp_data").num_columns(2).show(ui, |ui| {
        // CON-040: a connection's ends; an unplaced one takes them as entered (CON-033).
        if let Some(c) = d.connection.as_mut() {
            if c.unplaced {
                ends_rows(state, ui, i, &mut c.source, &mut c.target);
            } else {
                for (label, end) in [("Source", c.source), ("Target", c.target)] {
                    ui.label(i.tr(label));
                    ui.label(end_label(state, end));
                    ui.end_row();
                }
            }
        }
        let l = ui.label(i.tr("Connection designation"));
        ui.horizontal(|ui| {
            let r = ui
                .text_edit_singleline(&mut d.designation)
                .labelled_by(l.id);
            // Ctrl+N: the next free designation (CON-027).
            let ctrl_n = r.has_focus()
                && ui.input_mut(|inp| inp.consume_key(egui::Modifiers::COMMAND, egui::Key::N));
            if ui
                .button(i.tr("Next free"))
                .on_hover_text(i.tr("Ctrl+N: the next free connection designation"))
                .clicked()
                || ctrl_n
            {
                d.designation = state.next_free_designation(&d.designation);
            }
        });
        ui.end_row();
        field(ui, "Connection description", &mut d.description, rest);
        field(ui, "Cable / conduit (DT)", &mut d.cable, rest);
        // CON-034: a definition point takes the data of an existing connection.
        if d.connection.is_none() {
            ui.label("");
            if ui
                .add_enabled(rest, egui::Button::new(i.tr("Use existing connection…")))
                .clicked()
            {
                match state.session().and_then(|s| {
                    let o = s.doc.get(d.id)?;
                    Some(seized_core::unplaced::candidates(&s.doc, o, &s.connections))
                }) {
                    Some(Ok(list)) => d.existing = Some(list),
                    Some(Err(e)) => d.error = Some(e),
                    None => {}
                }
            }
            ui.end_row();
        }
        let l = ui.add_enabled(rest, egui::Label::new(i.tr("Connection colour / number")));
        ui.add_enabled_ui(rest, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut d.color).desired_width(80.0))
                    .labelled_by(l.id);
                // CON-030: the field's dialog only selects from the project's table.
                ui.menu_button("…", |ui| {
                    let lang = state.lang.clone();
                    for c in &colors {
                        let name = c.name.get(&lang, &lang).unwrap_or("");
                        if ui.button(format!("{} – {name}", c.code)).clicked() {
                            d.color = c.code.clone();
                            ui.close();
                        }
                    }
                });
                if let Some(name) = cd::color_name(&colors, d.color.trim(), &state.lang) {
                    ui.label(name.get(&state.lang, &state.lang).unwrap_or(""));
                }
            });
        });
        ui.end_row();
        field(ui, "Pair index", &mut d.pair_index, rest);
        let l = ui.add_enabled(rest, egui::Label::new(i.tr("Cross-section / diameter")));
        ui.add_enabled_ui(rest, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut d.cross_section).desired_width(80.0))
                    .labelled_by(l.id);
                unit_combo(ui, i, "cdp_cross_unit", &mut d.cross_unit, l.id);
                // CON-032: picking an entry fills value and unit.
                ui.menu_button("…", |ui| {
                    for r in &sections {
                        if ui
                            .button(format!("{} {}", r.value, r.unit.name()))
                            .clicked()
                        {
                            d.cross_section = r.value.clone();
                            d.cross_unit = r.unit;
                            ui.close();
                        }
                    }
                });
            });
        });
        ui.end_row();
        let l = ui.add_enabled(rest, egui::Label::new(i.tr("Length")));
        ui.add_enabled_ui(rest, |ui| {
            ui.horizontal(|ui| {
                let r = ui
                    .add(egui::TextEdit::singleline(&mut d.length).desired_width(80.0))
                    .labelled_by(l.id);
                // CON-031: a unit typed with the value ("5 ft") takes the unit's place.
                if r.lost_focus()
                    && let Some((v, Some(u))) = cd::parse_length(&d.length)
                {
                    d.length = format!("{v}");
                    d.length_unit = u;
                }
                unit_combo(ui, i, "cdp_length_unit", &mut d.length_unit, l.id);
            });
        });
        ui.end_row();
        field(ui, "Type designation", &mut d.type_designation, rest);
        if d.connection.is_none() {
            let l = ui.label(i.tr("Valid data"));
            unit_combo(ui, i, "cdp_valid", &mut d.valid, l.id);
            ui.end_row();
        }
        let l = ui.add_enabled(rest, egui::Label::new(i.tr("Function definition")));
        ui.add_enabled_ui(rest, |ui| {
            let defs = connection_definitions(state);
            let current = defs.iter().find(|(k, _)| *k == d.definition).map_or_else(
                || i.tr("From the connection points").to_string(),
                |(_, n)| i.tr(n).to_string(),
            );
            egui::ComboBox::from_id_salt("cdp_definition")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut d.definition,
                        String::new(),
                        i.tr("From the connection points"),
                    );
                    for (k, n) in defs {
                        ui.selectable_value(&mut d.definition, k.to_string(), i.tr(n));
                    }
                })
                .response
                .labelled_by(l.id);
        });
        ui.end_row();
        let l = ui.add_enabled(rest, egui::Label::new(i.tr("Representation type")));
        ui.add_enabled_ui(rest, |ui| {
            unit_combo(ui, i, "cdp_representation", &mut d.representation, l.id)
        });
        ui.end_row();
        ui.label("");
        // CON-024: a placed connection's direction is not changed here.
        let placed = d.connection.as_ref().is_some_and(|c| !c.unplaced);
        ui.add_enabled(
            rest && !placed,
            egui::Checkbox::new(&mut d.exchange, i.tr("Exchange source and target")),
        );
        ui.end_row();
    });
}

/// A connection's line format as edited (CON-041, CON-049): none takes what the layers give.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LineFormat {
    pub layer: Option<i64>,
    pub color: Option<i64>,
    pub thickness: String,
    pub line_type: Option<i64>,
}

impl LineFormat {
    /// The format object `o` gives.
    pub fn of(o: &Object) -> LineFormat {
        LineFormat {
            layer: int_of(o, cd::FORMAT[0]),
            color: int_of(o, cd::FORMAT[1]),
            thickness: number_text(seized_core::format::number(o, cd::FORMAT[2])),
            line_type: int_of(o, cd::FORMAT[3]),
        }
    }

    /// The values to store; a thickness that is no number is refused.
    pub fn props(&self) -> Result<Vec<(&'static str, Option<Value>)>, String> {
        let thickness = parse_number(&self.thickness)?;
        Ok(vec![
            (cd::FORMAT[0], self.layer.map(Value::Int)),
            (cd::FORMAT[1], self.color.map(Value::Int)),
            (cd::FORMAT[2], thickness.map(Value::Coord)),
            (cd::FORMAT[3], self.line_type.map(Value::Int)),
        ])
    }
}

/// The Connection graphic tab (CON-041): layer, colour, thickness and line type.
pub(crate) fn graphic_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut LineFormat) {
    let layers = state.layers();
    let lang = state.lang.clone();
    egui::Grid::new("cdp_graphic")
        .num_columns(2)
        .show(ui, |ui| {
            let layer_label = ui.label(i.tr("Layer"));
            let name = |id: Option<i64>| match (id, &layers) {
                (Some(id), Some(l)) => l
                    .get(id)
                    .map_or_else(|| id.to_string(), |l| l.description_in(&lang).to_string()),
                _ => i.tr("Derived").to_string(),
            };
            egui::ComboBox::from_id_salt("cdp_line_layer")
                .selected_text(name(d.layer))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.layer, None, i.tr("Derived"));
                    if let Some(l) = &layers {
                        for layer in l.iter().filter(|l| !l.three_d) {
                            ui.selectable_value(
                                &mut d.layer,
                                Some(layer.id),
                                layer.description_in(&lang),
                            );
                        }
                    }
                })
                .response
                .labelled_by(layer_label.id);
            ui.end_row();
            let l = ui.label(i.tr("Colour"));
            ui.horizontal(|ui| {
                let mut own = d.color.is_some();
                if ui.checkbox(&mut own, i.tr("Own")).changed() {
                    d.color = own.then_some(i64::from(seized_core::color::INK));
                }
                if let Some(c) = d.color.as_mut() {
                    ui.add(egui::DragValue::new(c).range(0..=255))
                        .labelled_by(l.id);
                }
            });
            ui.end_row();
            let l = ui.label(i.tr("Line thickness"));
            ui.text_edit_singleline(&mut d.thickness).labelled_by(l.id);
            ui.end_row();
            let type_label = ui.label(i.tr("Line type"));
            let lt = |v: Option<i64>| {
                v.map_or_else(
                    || i.tr("Derived").to_string(),
                    |c| {
                        i.tr(seized_core::format::LineType::from_code(c).name())
                            .to_string()
                    },
                )
            };
            egui::ComboBox::from_id_salt("cdp_line_type")
                .selected_text(lt(d.line_type))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.line_type, None, i.tr("Derived"));
                    for t in seized_core::format::LineType::ALL {
                        ui.selectable_value(&mut d.line_type, Some(t.code()), i.tr(t.name()));
                    }
                })
                .response
                .labelled_by(type_label.id);
            ui.end_row();
        });
    ui.label(i.tr(
        "Empty values take what the connection's layer gives; the line is drawn so after the next connection update",
    ));
}

/// The properties dialog (CON-027); true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DefinitionPointDialog,
) -> bool {
    ui.horizontal(|ui| {
        let tabs: &[(Tab, &str)] = if d.connection.is_some() {
            &[
                (Tab::Data, "Connection"),
                (Tab::Graphic, "Connection graphic"),
            ]
        } else {
            &[
                (Tab::Data, "Connection definition point"),
                (Tab::Display, "Display"),
                (Tab::Graphic, "Connection graphic"),
                (Tab::SymbolData, "Symbol data"),
            ]
        };
        for (tab, name) in tabs {
            ui.selectable_value(&mut d.tab, *tab, i.tr(name));
        }
        if d.interconnect.is_some() {
            ui.selectable_value(&mut d.tab, Tab::Interconnect, i.tr("Interconnect devices"));
        }
    });
    ui.separator();
    crate::multi_user_ui::fields(ui, i, |ui| match d.tab {
        // Its commands take effect at once; OK and Cancel are for the other tabs.
        Tab::Interconnect => {
            if let Some(x) = &mut d.interconnect {
                crate::interconnect_ui::body(state, ui, i, x);
            }
        }
        Tab::Data => data_tab(state, ui, i, d),
        Tab::Display => {
            let lang = state.lang.clone();
            if let Some(disp) = d.display.as_mut()
                && let Some(crate::arrangement_ui::Request::Save(name, default)) =
                    crate::arrangement_ui::tab_ui(
                        ui,
                        i,
                        &lang,
                        &state.translation_languages(),
                        disp,
                        0,
                    )
                && let Err(e) = state.save_named_arrangement(disp, &name, default)
            {
                d.error = Some(e);
            }
        }
        Tab::Graphic => graphic_tab(state, ui, i, &mut d.line),
        Tab::SymbolData => {
            ui.label(i.tr("Variant"));
            for (v, name) in [
                (VariantName::A, "A: on a vertical line"),
                (VariantName::B, "B: on a horizontal line"),
            ] {
                ui.radio_value(&mut d.variant, v, i.tr(name));
            }
        }
    });
    // CON-034: the list of connections to use, best first; a click uses one.
    if let Some(list) = d.existing.clone() {
        ui.separator();
        ui.label(i.tr("Use the data of the connection:"));
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .max_height(160.0)
            .show(ui, |ui| {
                if list.is_empty() {
                    ui.weak(i.tr("No connection fits"));
                }
                for id in &list {
                    let Some(c) = state
                        .session()
                        .and_then(|s| s.doc.get(*id))
                        .and_then(seized_core::connection::ConnectionRef::of)
                    else {
                        continue;
                    };
                    // CAB-015: a cable's connection is named with its cable.
                    let cable = if c.0.text(Block::Device.key()).is_empty() {
                        String::new()
                    } else {
                        let blocks = seized_core::device_tag::blocks_of(c.0);
                        let full =
                            seized_core::device_tag::full(&blocks, &state.page_structure.syntax);
                        format!("{full}: ")
                    };
                    let text = format!(
                        "{cable}{} {} – {} ({})",
                        c.0.text(cd::DESIGNATION_KEY),
                        end_label(state, c.source()),
                        end_label(state, c.target()),
                        i.tr(c.administration().name())
                    );
                    if ui.button(text.trim()).clicked() {
                        chosen = Some(*id);
                    }
                }
            });
        if let Some(from) = chosen {
            match state.use_existing_connection(d.id, from) {
                Ok(()) => return true,
                Err(e) => d.error = Some(e),
            }
        }
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_definition_point(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The project's connection colour table (CON-030) and cross-section table (CON-032) as
/// edited; OK writes both to the project settings.
#[derive(Debug, Clone, PartialEq)]
pub struct TablesDialog {
    pub colors: Vec<cd::ColorEntry>,
    pub sections: Vec<cd::CrossSection>,
    /// The colour table shows, else the cross-sections.
    pub show_colors: bool,
}

impl AppState {
    /// Project data > Connection colours and cross-sections.
    pub fn open_connection_tables(&mut self) {
        self.dialog = Some(Dialog::ConnectionTables(Box::new(TablesDialog {
            colors: cd::parse_color_table(&self.settings.text(cd::COLOR_TABLE_SETTING)),
            sections: cd::parse_cross_section_table(
                &self.settings.text(cd::CROSS_SECTION_TABLE_SETTING),
            ),
            show_colors: true,
        })));
    }

    /// Translates the colour names of `colors` into the project's translation languages
    /// with the dictionary (CON-030); returns how many names changed.
    pub fn translate_color_names(
        &mut self,
        colors: &mut [cd::ColorEntry],
    ) -> Result<usize, String> {
        let config = seized_core::translation::Config::of(&self.settings);
        if config.targets.is_empty() {
            return Err("Add translation languages in the translation settings".into());
        }
        let mut t = seized_core::translation::Translator::new(&self.dictionary()?.dict, config);
        let mut n = 0;
        for r in colors {
            if let Some(name) = t.text(&r.name).filter(|x| *x != r.name) {
                r.name = name;
                n += 1;
            }
        }
        Ok(n)
    }

    fn apply_connection_tables(&mut self, d: &TablesDialog) -> Result<(), String> {
        if let Some(r) = d.colors.iter().find(|r| r.code.trim().is_empty()) {
            return Err(format!(
                "A colour without a code: {}",
                r.name.get(&self.lang, &self.lang).unwrap_or("")
            ));
        }
        self.set_setting(
            cd::COLOR_TABLE_SETTING,
            Value::Text(cd::color_table_text(&d.colors)),
        )?;
        self.set_setting(
            cd::CROSS_SECTION_TABLE_SETTING,
            Value::Text(cd::cross_section_table_text(&d.sections)),
        )
    }
}

/// The tables dialog; true when it closes.
pub fn tables_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut TablesDialog) -> bool {
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.show_colors, true, i.tr("Connection colours"));
        ui.selectable_value(
            &mut d.show_colors,
            false,
            i.tr("Cross-sections / diameters"),
        );
    });
    ui.separator();
    let lang = state.lang.clone();
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .show(ui, |ui| {
            if d.show_colors {
                let mut remove = None;
                egui::Grid::new("connection_colors")
                    .num_columns(4)
                    .striped(true)
                    .show(ui, |ui| {
                        let code_header = ui.strong(i.tr("Colour code"));
                        let name_header = ui.strong(i.tr("Colour name"));
                        let color_header = ui.strong(i.tr("Display colour"));
                        ui.label("");
                        ui.end_row();
                        for (k, r) in d.colors.iter_mut().enumerate() {
                            ui.add(egui::TextEdit::singleline(&mut r.code).desired_width(70.0))
                                .labelled_by(code_header.id);
                            let mut name = r.name.get_exact(&lang).unwrap_or("").to_string();
                            if ui
                                .text_edit_singleline(&mut name)
                                .labelled_by(name_header.id)
                                .changed()
                            {
                                r.name.set(lang.clone(), name);
                            }
                            let mut c = i64::from(r.display);
                            if ui
                                .add(egui::DragValue::new(&mut c).range(0..=255))
                                .labelled_by(color_header.id)
                                .changed()
                            {
                                r.display = c.clamp(0, 255) as u8;
                            }
                            if ui.button(i.tr("Delete")).clicked() {
                                remove = Some(k);
                            }
                            ui.end_row();
                        }
                    });
                if let Some(k) = remove {
                    d.colors.remove(k);
                }
                // CON-030: the names translated automatically, with the dictionary.
                if ui
                    .button(i.tr("Translate"))
                    .on_hover_text(i.tr("Translate the colour names with the dictionary"))
                    .clicked()
                {
                    state.status = match state.translate_color_names(&mut d.colors) {
                        Ok(n) => format!("{n} {}", i.tr("colour names translated")),
                        Err(e) => i.tr(&e).to_string(),
                    };
                }
                if ui.button(i.tr("New")).clicked() {
                    d.colors.push(cd::ColorEntry {
                        code: String::new(),
                        name: MlText::new(),
                        display: seized_core::color::INK,
                    });
                }
            } else {
                let mut remove = None;
                egui::Grid::new("connection_sections")
                    .num_columns(3)
                    .striped(true)
                    .show(ui, |ui| {
                        let value_header = ui.strong(i.tr("Cross-section / diameter"));
                        let unit_header = ui.strong(i.tr("Unit"));
                        ui.label("");
                        ui.end_row();
                        for (k, r) in d.sections.iter_mut().enumerate() {
                            ui.add(egui::TextEdit::singleline(&mut r.value).desired_width(80.0))
                                .labelled_by(value_header.id);
                            unit_combo(
                                ui,
                                i,
                                &format!("section_unit_{k}"),
                                &mut r.unit,
                                unit_header.id,
                            );
                            if ui.button(i.tr("Delete")).clicked() {
                                remove = Some(k);
                            }
                            ui.end_row();
                        }
                    });
                if let Some(k) = remove {
                    d.sections.remove(k);
                }
                if ui.button(i.tr("New")).clicked() {
                    d.sections.push(cd::CrossSection {
                        value: String::new(),
                        unit: cd::CrossSectionUnit::Mm2,
                    });
                }
            }
        });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_connection_tables(d) {
            Ok(()) => true,
            Err(e) => {
                state.report_error(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}
