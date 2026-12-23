//! The property tabs of topology objects (T7.18…T7.20, T14.18, ADR-0110, ADR-0265; spec
//! CAB-047, CAB-048, CAB-054, CAB-059, CAB-060, CAB-061): a routing path's or point's data
//! with the path's connection filter, a topology function's connection point pattern, and a
//! structure routing point's connected structures.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::command::Change;
use seized_core::device_tag;
use seized_core::function::{self, Function};
use seized_core::object::{Object, ObjectId};
use seized_core::routing as rt;
use seized_core::routing3d::RoutingDirection;
use seized_core::scheme::SchemeSet;
use seized_core::topology::{self as tp, PatternPoint, Status};
use seized_core::topology_structures as ts;
use seized_core::value::{MlText, Value};

use crate::filter_ui::{FilterDialog, FilterTarget};
use crate::i18n::I18n;
use crate::state::AppState;

/// The user setting naming the pattern tab's column scheme (CAB-060).
pub const COLUMN_SCHEME_SETTING: &str = "user.topology.pattern_column_scheme";
const COLUMN_SCHEME_GROUP: &str = "columns.connection_point_pattern";
const COLUMN_SCHEME_KEY: &str = "columns";

/// A column of the connection point pattern tab (CAB-060).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    Designation,
    Plug,
    Bus,
    Level,
    Index,
    X,
    Y,
    Z,
    Direction,
    VectorX,
    VectorY,
    VectorZ,
    Extra,
    Category,
    Dimension,
    MinCrossSection,
    MaxCrossSection,
    MaxConnections,
    DualSleeve,
    MinAwg,
    MaxAwg,
    Termination,
}

impl Column {
    /// Every column with its key in a scheme and its title, in the shipped order.
    const ALL: [(Column, &'static str, &'static str); 22] = [
        (
            Column::Designation,
            "designation",
            "Connection point designation",
        ),
        (Column::Plug, "plug", "Plug designation"),
        (Column::Bus, "bus", "Bus interface name"),
        (Column::Level, "level", "Level"),
        (Column::Index, "index", "Internal / external index"),
        (Column::X, "x", "X"),
        (Column::Y, "y", "Y"),
        (Column::Z, "z", "Z"),
        (Column::Direction, "direction", "Routing direction"),
        (Column::VectorX, "vector_x", "X vector"),
        (Column::VectorY, "vector_y", "Y vector"),
        (Column::VectorZ, "vector_z", "Z vector"),
        (Column::Extra, "extra", "Additional length"),
        (Column::Category, "category", "Connection category"),
        (Column::Dimension, "dimension", "Connection dimension"),
        (
            Column::MinCrossSection,
            "min_cross_section",
            "Minimum cross-section",
        ),
        (
            Column::MaxCrossSection,
            "max_cross_section",
            "Maximum cross-section",
        ),
        (
            Column::MaxConnections,
            "max_connections",
            "Maximum number of connections",
        ),
        (Column::DualSleeve, "dual_sleeve", "Dual sleeve prescribed"),
        (Column::MinAwg, "min_awg", "Minimum AWG"),
        (Column::MaxAwg, "max_awg", "Maximum AWG"),
        (
            Column::Termination,
            "termination",
            "Wire termination processing",
        ),
    ];

    /// Whether the column identifies the point: editable with the part's pattern too.
    fn identifies(self) -> bool {
        matches!(
            self,
            Column::Designation | Column::Plug | Column::Bus | Column::Level | Column::Index
        )
    }

    /// The columns `keys` name, in their order.
    fn of(keys: &[String]) -> Vec<(Column, &'static str)> {
        keys.iter()
            .filter_map(|k| Column::ALL.iter().find(|(_, key, _)| key == k))
            .map(|(c, _, title)| (*c, *title))
            .collect()
    }

    /// The cell of point `p`, named by the column's title `label`.
    fn ui(self, ui: &mut egui::Ui, i: &I18n, p: &mut PatternPoint, label: egui::Id) {
        let text = |ui: &mut egui::Ui, t: &mut String| {
            ui.add(egui::TextEdit::singleline(t).desired_width(70.0))
                .labelled_by(label);
        };
        let number = |ui: &mut egui::Ui, v: &mut f64| {
            ui.add(egui::DragValue::new(v).speed(1.0))
                .labelled_by(label);
        };
        // Empty stands for any cross-section.
        let limit = |ui: &mut egui::Ui, v: &mut Option<f64>| {
            let mut n = v.unwrap_or(0.0);
            ui.add(egui::DragValue::new(&mut n).range(0.0..=10_000.0))
                .labelled_by(label);
            *v = (n > 0.0).then_some(n);
        };
        match self {
            Column::Designation => text(ui, &mut p.designation),
            Column::Plug => text(ui, &mut p.plug),
            Column::Bus => text(ui, &mut p.bus),
            Column::Level => {
                ui.add(egui::DragValue::new(&mut p.level).range(0..=1000))
                    .labelled_by(label);
            }
            Column::Index => {
                let name = |n: i64| match n {
                    1 => "Internal",
                    2 => "External",
                    _ => "Undefined",
                };
                egui::ComboBox::from_id_salt(ui.next_auto_id())
                    .selected_text(i.tr(name(p.index)))
                    .show_ui(ui, |ui| {
                        for n in 0..=2 {
                            ui.selectable_value(&mut p.index, n, i.tr(name(n)));
                        }
                    })
                    .response
                    .labelled_by(label);
            }
            Column::X => number(ui, &mut p.x),
            Column::Y => number(ui, &mut p.y),
            Column::Z => number(ui, &mut p.z),
            Column::Direction => {
                egui::ComboBox::from_id_salt(ui.next_auto_id())
                    .selected_text(i.tr(RoutingDirection::from_code(p.direction).label()))
                    .show_ui(ui, |ui| {
                        for d in RoutingDirection::ALL {
                            ui.selectable_value(&mut p.direction, d.code(), i.tr(d.label()));
                        }
                    })
                    .response
                    .labelled_by(label);
            }
            Column::VectorX => number(ui, &mut p.vector[0]),
            Column::VectorY => number(ui, &mut p.vector[1]),
            Column::VectorZ => number(ui, &mut p.vector[2]),
            Column::Extra => number(ui, &mut p.extra),
            Column::Category => {
                ui.add(egui::DragValue::new(&mut p.category))
                    .labelled_by(label);
            }
            Column::Dimension => text(ui, &mut p.dimension),
            Column::MinCrossSection => limit(ui, &mut p.min_cross_section),
            Column::MaxCrossSection => limit(ui, &mut p.max_cross_section),
            Column::MaxConnections => {
                ui.add(egui::DragValue::new(&mut p.max_connections).range(0..=1000))
                    .labelled_by(label);
            }
            Column::DualSleeve => {
                ui.checkbox(&mut p.dual_sleeve, "").labelled_by(label);
            }
            Column::MinAwg => text(ui, &mut p.min_awg),
            Column::MaxAwg => text(ui, &mut p.max_awg),
            Column::Termination => {
                ui.add(egui::DragValue::new(&mut p.termination))
                    .labelled_by(label);
            }
        }
    }
}

fn scheme_values(columns: &[String]) -> BTreeMap<String, Value> {
    BTreeMap::from([(
        COLUMN_SCHEME_KEY.to_string(),
        Value::Text(columns.join(",")),
    )])
}

/// The pattern tab's column schemes (CAB-060): the shipped one shows every column.
pub fn default_column_schemes() -> SchemeSet {
    let all: Vec<String> = Column::ALL.iter().map(|(_, k, _)| k.to_string()).collect();
    SchemeSet::new(COLUMN_SCHEME_GROUP, scheme_values(&all))
}

/// The connection point pattern tab as edited (CAB-060).
#[derive(Debug, Clone, PartialEq)]
pub struct PatternEdit {
    /// A local pattern, stored on the function and editable; otherwise the part's, whose
    /// identifying fields alone are edited.
    pub local: bool,
    pub rows: Vec<(PatternPoint, Status)>,
    /// The columns shown, by key.
    pub columns: Vec<String>,
    /// The name typed for a new column scheme.
    pub scheme_name: String,
}

/// A path's connection filter as edited (CAB-054): the project's values and those the path
/// has already, each on or off, under one general switch.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FilterEdit {
    pub active: bool,
    pub values: Vec<(String, bool)>,
}

impl FilterEdit {
    fn of(state: &AppState, path: Option<&Object>) -> FilterEdit {
        let chosen = path.map_or_else(
            Vec::new,
            seized_core::topology_network::chosen_filter_values,
        );
        let mut values: Vec<(String, bool)> = rt::offered_filter_values(&state.settings)
            .into_iter()
            .map(|v| {
                let on = chosen.contains(&v);
                (v, on)
            })
            .collect();
        for v in chosen {
            if !values.iter().any(|(x, _)| *x == v) {
                values.push((v, true));
            }
        }
        FilterEdit {
            active: path.is_none_or(|o| o.get(rt::FILTER_OFF_KEY) != Some(&Value::Bool(true))),
            values,
        }
    }

    fn changes(&self, o: &Object) -> Vec<Change> {
        let chosen: Vec<&str> = self
            .values
            .iter()
            .filter(|(_, on)| *on)
            .map(|(v, _)| v.as_str())
            .collect();
        let text = chosen.join(";");
        let mut out = Vec::new();
        if o.text(rt::FILTER_KEY) != text {
            out.push(text_change(o.id, rt::FILTER_KEY, &text));
        }
        if (o.get(rt::FILTER_OFF_KEY) == Some(&Value::Bool(true))) == self.active {
            out.push(Change::SetProp {
                id: o.id,
                key: rt::FILTER_OFF_KEY.into(),
                slot: 0,
                value: (!self.active).then_some(Value::Bool(true)),
            });
        }
        out
    }

    fn ui(&mut self, ui: &mut egui::Ui, i: &I18n) {
        ui.checkbox(&mut self.active, i.tr("Filter active"));
        if self.values.is_empty() {
            ui.weak(i.tr("The project settings list no filter values"));
        }
        ui.add_enabled_ui(self.active, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("connection_filter_values")
                .max_height(180.0)
                .show(ui, |ui| {
                    for (v, on) in &mut self.values {
                        ui.checkbox(on, v.as_str());
                    }
                });
        });
    }
}

/// The connection filter dialog over one or several paths (CAB-054).
#[derive(Debug, Clone, PartialEq)]
pub struct FilterWindow {
    pub paths: Vec<ObjectId>,
    pub edit: FilterEdit,
}

/// What the topology tabs edit of a function.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TopologyEdit {
    /// A routing path's or point's manual routing length in mm, as typed; empty: computed
    /// (CAB-059).
    pub routing_length: String,
    /// A routing path's type in the dialog's language (CAB-048).
    pub path_type: String,
    /// A partial path's direction (CAB-047).
    pub direction: i64,
    /// An unplaced path's ends (CAB-046: networks without graphics).
    pub ends: [Option<ObjectId>; 2],
    pub filter: FilterEdit,
    /// A topology function's connection point pattern; none for others.
    pub pattern: Option<PatternEdit>,
    /// A structure routing point's connected-structures filter (CAB-061).
    pub structures: Option<Box<FilterDialog>>,
}

fn text_change(id: ObjectId, key: &str, text: &str) -> Change {
    Change::SetProp {
        id,
        key: key.into(),
        slot: 0,
        value: (!text.is_empty()).then(|| Value::Text(text.to_string())),
    }
}

fn direction_of(o: &Object) -> i64 {
    match o.get(rt::DIRECTION_KEY) {
        Some(Value::Int(d)) => *d,
        _ => 0,
    }
}

fn ends_of(o: &Object) -> [Option<ObjectId>; 2] {
    [tp::SOURCE_KEY, tp::TARGET_KEY].map(|k| o.text(k).parse().ok().map(ObjectId))
}

impl TopologyEdit {
    /// The values of `o`; empty for what is no topology object.
    pub fn of(state: &AppState, o: &Object) -> TopologyEdit {
        let Some(s) = state.session() else {
            return TopologyEdit::default();
        };
        if tp::nav_kind(o).is_none() {
            return TopologyEdit::default();
        }
        TopologyEdit {
            routing_length: tp::manual_length(o)
                .map(|l| l.to_string())
                .unwrap_or_default(),
            path_type: tp::path_type(o, &state.lang, &state.lang).to_string(),
            direction: direction_of(o),
            ends: ends_of(o),
            filter: if tp::is_path(o) {
                FilterEdit::of(state, Some(o))
            } else {
                FilterEdit::default()
            },
            pattern: tp::is_topology_function(o).then(|| PatternEdit {
                local: tp::local_pattern(o).is_some(),
                rows: tp::pattern(&s.doc, o, &state.completion()),
                columns: state.pattern_columns(),
                scheme_name: String::new(),
            }),
            structures: tp::is_structure_routing_point(o).then(|| {
                Box::new(FilterDialog {
                    target: FilterTarget::Functions,
                    scheme: String::new(),
                    activate: false,
                    filter: ts::filter_of(o),
                    name: String::new(),
                    message: None,
                    find: String::new(),
                })
            }),
        }
    }

    /// The changes OK makes at `o`.
    pub fn changes(&self, state: &AppState, o: &Object) -> Result<Vec<Change>, String> {
        let mut out = Vec::new();
        let doc = &state.session().ok_or("no project is open")?.doc;
        if let Some(p) = &self.pattern {
            let rows: Vec<PatternPoint> = p
                .rows
                .iter()
                .filter(|(_, s)| *s != Status::PartOnly)
                .map(|(r, _)| r.clone())
                .collect();
            let stored = tp::local_pattern(o);
            if p.local {
                if stored.as_ref() != Some(&rows) {
                    out.push(tp::set_local_pattern(o.id, Some(&rows)));
                }
            } else if stored.is_some() {
                // Back to the part's pattern as it is.
                out.push(tp::set_local_pattern(o.id, None));
            } else {
                out.extend(tp::set_renamed_points(doc, o, &rows, &state.completion()));
            }
        }
        if let Some(d) = &self.structures
            && ts::filter_of(o) != d.filter
        {
            out.push(ts::set_filter(o.id, &d.filter));
        }
        let path = tp::is_path(o);
        if path || tp::is_routing_point(o) {
            let typed = self.routing_length.trim().replace(',', ".");
            let length = if typed.is_empty() {
                None
            } else {
                Some(
                    typed
                        .parse::<f64>()
                        .ok()
                        .filter(|l| *l >= 0.0)
                        .ok_or("The routing length is a length in mm")?,
                )
            };
            if tp::manual_length(o) != length {
                out.push(Change::SetProp {
                    id: o.id,
                    key: tp::LENGTH_KEY.into(),
                    slot: 0,
                    value: length.map(Value::Dec),
                });
            }
        }
        if !path {
            return Ok(out);
        }
        if tp::path_type(o, &state.lang, &state.lang) != self.path_type.trim() {
            let mut ml = match o.get(tp::PATH_TYPE_KEY) {
                Some(Value::MlText(m)) => m.clone(),
                _ => MlText::new(),
            };
            ml.set(state.lang.clone(), self.path_type.trim());
            out.push(Change::set(o.id, tp::PATH_TYPE_KEY, Value::MlText(ml)));
        }
        if direction_of(o) != self.direction {
            out.push(Change::set(
                o.id,
                rt::DIRECTION_KEY,
                Value::Int(self.direction),
            ));
        }
        if ends_of(o) != self.ends {
            if self.ends[0].is_some() && self.ends[0] == self.ends[1] {
                return Err("A routing path cannot be closed".into());
            }
            for (key, end) in [tp::SOURCE_KEY, tp::TARGET_KEY].into_iter().zip(self.ends) {
                let text = end.map(|e| e.to_string()).unwrap_or_default();
                out.push(text_change(o.id, key, &text));
            }
        }
        out.extend(self.filter.changes(o));
        Ok(out)
    }
}

impl AppState {
    /// The chosen column scheme of the pattern tab; Default when it is gone.
    fn pattern_column_scheme(&self) -> String {
        let name = self.settings.text(COLUMN_SCHEME_SETTING);
        if self.pattern_column_schemes.get(&name).is_some() {
            name.to_string()
        } else {
            seized_core::scheme::DEFAULT_SCHEME.to_string()
        }
    }

    /// The pattern tab's columns by the chosen scheme (CAB-060).
    pub fn pattern_columns(&self) -> Vec<String> {
        self.pattern_column_schemes
            .get(&self.pattern_column_scheme())
            .and_then(|s| s.values.get(COLUMN_SCHEME_KEY))
            .and_then(Value::as_text)
            .unwrap_or("")
            .split(',')
            .filter(|k| !k.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// A scheme toolbar command on the pattern tab's column schemes (CAB-060, UI-041).
    fn run_pattern_column_scheme(
        &mut self,
        cmd: crate::widgets::SchemeCmd,
        p: &mut PatternEdit,
        i: &I18n,
    ) -> Result<(), String> {
        let current = scheme_values(&p.columns);
        let selected = self.pattern_column_scheme();
        let config_root = self.config.root.clone();
        let out = crate::widgets::run_scheme_cmd(
            cmd,
            crate::widgets::SchemeTarget {
                set: &mut self.pattern_column_schemes,
                selected: &selected,
                origin: seized_core::scheme::SchemeOrigin::User,
                config_root: &config_root,
            },
            &mut p.scheme_name,
            || current,
            i,
        )?;
        if out.changed {
            self.save_user_schemes(&self.pattern_column_schemes)?;
        }
        if let Some(n) = out.selected {
            self.set_setting(COLUMN_SCHEME_SETTING, Value::Text(n))?;
            p.columns = self.pattern_columns();
        }
        if let Some(m) = out.status {
            self.status = m;
        }
        Ok(())
    }

    /// "Update connection point pattern" (CAB-060): the part's pattern with the points of
    /// the device's functions becomes the local pattern of topology function `id`.
    pub fn update_pattern(&self, id: ObjectId, p: &mut PatternEdit) {
        if let Some(s) = self.session()
            && let Some(o) = s.doc.get(id)
        {
            p.local = true;
            p.rows = tp::updated_pattern(&s.doc, o, &self.completion())
                .into_iter()
                .map(|r| (r, Status::Unchanged))
                .collect();
        }
    }

    /// Opens the connection filter dialog of `paths` (CAB-054), as the first has it.
    pub fn open_connection_filter(&mut self, paths: Vec<ObjectId>) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let paths: Vec<ObjectId> = paths
            .into_iter()
            .filter(|id| doc.get(*id).is_some_and(tp::is_path))
            .collect();
        let first = paths.first().ok_or("Select routing paths")?;
        let edit = FilterEdit::of(self, doc.get(*first));
        self.topology_nav.filter = Some(FilterWindow { paths, edit });
        Ok(())
    }

    /// OK of the connection filter dialog: every path takes its values, as one step.
    pub fn apply_connection_filter(&mut self) -> Result<(), String> {
        let w = self
            .topology_nav
            .filter
            .clone()
            .ok_or("The dialog is not open")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = w
            .paths
            .iter()
            .filter_map(|id| doc.get(*id))
            .flat_map(|o| w.edit.changes(o))
            .collect();
        self.topology_step("Connection filter", changes)?;
        self.topology_nav.filter = None;
        Ok(())
    }
}

/// The connection filter dialog, while open (CAB-054).
pub fn filter_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.topology_nav.filter.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Connection filter"))
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(format!("{}: {}", i.tr("Routing paths"), w.paths.len()));
            w.edit.ui(ui, &i);
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    if answer != Some(false) {
        state.topology_nav.filter = Some(w);
    }
    if answer == Some(true)
        && let Err(e) = state.apply_connection_filter()
    {
        state.status = e;
    }
}

/// The routing path / routing point tab (CAB-059): the routing length, empty for the one
/// computed from the drawing and the page scale; a path's type (CAB-048), ends, partial
/// path's direction (CAB-047) and connection filter (CAB-054).
pub fn topology_tab(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    id: ObjectId,
    e: &mut TopologyEdit,
) {
    let Some((s, o)) = state.session().and_then(|s| Some((s, s.doc.get(id)?))) else {
        return;
    };
    let path = tp::is_path(o);
    let partial = rt::is_partial(o);
    let c = state.completion();
    egui::Grid::new("component_topology")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Routing length (mm)"));
            ui.text_edit_singleline(&mut e.routing_length)
                .labelled_by(l.id);
            ui.end_row();
            if !path {
                return;
            }
            if partial {
                let label = |d: i64| match d {
                    rt::UP => "Upwards",
                    rt::DOWN => "Downwards",
                    _ => "None",
                };
                let l = ui.label(i.tr("Direction"));
                egui::ComboBox::from_id_salt("partial_direction")
                    .selected_text(i.tr(label(e.direction)))
                    .show_ui(ui, |ui| {
                        for d in [0, rt::UP, rt::DOWN] {
                            ui.selectable_value(&mut e.direction, d, i.tr(label(d)));
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.end_row();
            } else {
                ui.label(i.tr("Routing length (automatic)"));
                ui.label(
                    tp::automatic_length(&s.doc, o)
                        .map(|l| format!("{l:.1}"))
                        .unwrap_or_default(),
                );
                ui.end_row();
            }
            let l = ui.label(i.tr("Routing path type"));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut e.path_type).labelled_by(l.id);
                // CAB-048: types entered before are offered.
                egui::ComboBox::from_id_salt("path_types")
                    .selected_text("")
                    .width(18.0)
                    .show_ui(ui, |ui| {
                        for t in tp::path_types_in_use(&s.doc, &state.lang, &state.lang) {
                            if ui.selectable_label(e.path_type == t, &t).clicked() {
                                e.path_type = t;
                            }
                        }
                    })
                    .response
                    .on_hover_text(i.tr("Types entered before"))
                    .labelled_by(l.id);
            });
            ui.end_row();
            if partial {
                return;
            }
            let shown = |id: Option<ObjectId>| {
                id.and_then(|id| s.doc.get(id))
                    .map(|e| device_tag::shown(&s.doc, e, &c))
                    .unwrap_or_default()
            };
            let placed = Function(o).is_placed(&s.doc);
            for (k, label) in ["Source", "Target"].into_iter().enumerate() {
                let l = ui.label(i.tr(label));
                if placed {
                    ui.label(shown(e.ends[k]));
                } else {
                    egui::ComboBox::from_id_salt(("path_end", k))
                        .selected_text(shown(e.ends[k]))
                        .show_ui(ui, |ui| {
                            for (_, name, end) in tp::navigator(&s.doc, None, &c)
                                .into_iter()
                                .filter(|(kind, _, _)| *kind != tp::NavKind::Path)
                            {
                                ui.selectable_value(&mut e.ends[k], Some(end.id), name);
                            }
                        })
                        .response
                        .labelled_by(l.id);
                }
                ui.end_row();
            }
        });
    if path {
        ui.separator();
        ui.strong(i.tr("Connection filter"));
        e.filter.ui(ui, i);
    }
}

/// The connection point pattern tab (CAB-060): local or the part's; a local pattern's rows
/// are edited, with their status against the part's; of the part's only the identifying
/// fields.
pub fn pattern_tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    id: ObjectId,
    e: &mut TopologyEdit,
) {
    let Some(p) = e.pattern.as_mut() else {
        return;
    };
    let mut cmd = None;
    ui.horizontal(|ui| {
        ui.checkbox(&mut p.local, i.tr("Local connection point pattern"));
        if ui.button(i.tr("Update connection point pattern")).clicked() {
            state.update_pattern(id, p);
        }
        crate::widgets::form_menu_button(ui, i.tr("Columns…"), |ui| {
            cmd = crate::widgets::scheme_bar(
                ui,
                i,
                "pattern_column_schemes",
                &state.pattern_column_schemes,
                &state.pattern_column_scheme(),
            );
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut p.scheme_name)
                    .labelled_by(l.id);
            });
            ui.separator();
            let candidates: Vec<(String, String)> = Column::ALL
                .iter()
                .map(|(_, k, t)| (k.to_string(), t.to_string()))
                .collect();
            crate::widgets::KeyList {
                id_salt: "pattern_columns",
                candidates: &candidates,
                fixed: &["designation"],
                editable: true,
            }
            .show(ui, i, &mut p.columns);
        });
    });
    if let Some(cmd) = cmd
        && let Err(e) = state.run_pattern_column_scheme(cmd, p, i)
    {
        state.status = e;
    }
    let local = p.local;
    let columns = Column::of(&p.columns);
    let mut remove = None;
    egui::ScrollArea::both()
        .vscroll(crate::multi_user_ui::scrolls(ui))
        .max_height(320.0)
        .show(ui, |ui| {
            egui::Grid::new("component_pattern")
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Row", "Status"] {
                        ui.strong(i.tr(h));
                    }
                    let titles: Vec<egui::Id> = columns
                        .iter()
                        .map(|(_, title)| ui.strong(i.tr(title)).id)
                        .collect();
                    ui.end_row();
                    for (k, (row, status)) in p.rows.iter_mut().enumerate() {
                        ui.label((k + 1).to_string());
                        ui.label(i.tr(match status {
                            Status::Unchanged => "As the part",
                            Status::PartOnly => "On the part only",
                            Status::FunctionOnly => "On the function only",
                        }));
                        for ((column, _), title) in columns.iter().zip(&titles) {
                            let on = *status != Status::PartOnly && (local || column.identifies());
                            ui.add_enabled_ui(on, |ui| column.ui(ui, i, row, *title));
                        }
                        if ui
                            .add_enabled(local, egui::Button::new(i.tr("Remove")))
                            .clicked()
                        {
                            remove = Some(k);
                        }
                        ui.end_row();
                    }
                });
        });
    if let Some(k) = remove {
        p.rows.remove(k);
    }
    if local && ui.button(i.tr("Add point")).clicked() {
        p.rows.push((PatternPoint::default(), Status::FunctionOnly));
    }
}

/// A structure routing point's connected structures (CAB-042, CAB-061): the filter of the
/// functions that may be connected to it, and the topology functions of its structure.
pub fn connected_structures_tab(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    id: ObjectId,
    e: &mut TopologyEdit,
) {
    use seized_core::filter::{Criterion, Operator, Row};
    ui.strong(i.tr("Connected structures"));
    if let Some(d) = e.structures.as_mut() {
        crate::filter_ui::rows_table(state, ui, i, d);
        if ui.button(i.tr("Add criterion")).clicked() {
            d.filter.rows.push(Row::Criterion(Criterion::new(
                seized_core::identifier::Block::LocationDesignation.key(),
                Operator::Equal,
                "",
            )));
        }
    }
    ui.separator();
    let Some((s, o)) = state.session().and_then(|s| Some((s, s.doc.get(id)?))) else {
        return;
    };
    let mine = ts::structure_of(o);
    let c = state.completion();
    let functions: Vec<String> = s
        .doc
        .of_class(function::CLASS)
        .filter(|f| f.id != o.id && tp::is_topology_function(f))
        .filter(|f| ts::structure_of(f) == mine)
        .map(|f| device_tag::shown(&s.doc, f, &c))
        .collect();
    ui.label(i.tr("Topology functions of this structure"));
    if functions.is_empty() {
        ui.weak(i.tr("None"));
    }
    for f in functions {
        ui.label(f);
    }
}
